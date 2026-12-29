//! Numeric local connections to the current management WebSocket.
use super::{MESSAGE_BYTES, PROTOCOL, accepted_upgrade, before_deadline};
use http_body_util::{BodyExt, Empty, Full};
use hyper::{Request, StatusCode, body::Bytes, client::conn::http1, header, upgrade::Upgraded};
use hyper_util::rt::TokioIo;
use std::{future::Future, net::SocketAddr, time::Duration};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    net::TcpStream,
    time::Instant,
};
use tokio_tungstenite::{
    WebSocketStream,
    tungstenite::{
        handshake::client::generate_key,
        protocol::{Role, WebSocketConfig},
    },
};
use uuid::Uuid;

const CONNECT_TIME: Duration = Duration::from_secs(10);
pub type WebSocket = WebSocketStream<TokioIo<Upgraded>>;
pub type HttpMethod = hyper::Method;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Address,
    Unauthorized,
    Protocol,
    Transport,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MachineUpgradeError {
    Connection(Error),
    Changed,
    Unavailable,
}
impl From<Error> for MachineUpgradeError {
    fn from(error: Error) -> Self {
        Self::Connection(error)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MachineRoute {
    pub scope_id: Uuid,
    pub physical_connection_id: Uuid,
}
impl MachineRoute {
    pub fn new(scope_id: Uuid, physical_connection_id: Uuid) -> Result<Self, Error> {
        if scope_id.is_nil() || physical_connection_id.is_nil() {
            return Err(Error::Protocol);
        }
        Ok(Self {
            scope_id,
            physical_connection_id,
        })
    }
}

#[derive(Clone, Copy)]
pub struct Loopback(SocketAddr);

/// HTTP errors distinguish requests which could not start from changes whose
/// response was lost after sending. Never automatically retry the latter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HttpError {
    Unauthorized,
    BeforeSend,
    Unknown,
    Rejected(u16),
    Unavailable,
}

#[derive(Clone, Debug)]
pub struct HttpResponse {
    pub status: StatusCode,
    pub body: Vec<u8>,
}

impl Loopback {
    /// An owned one-request HTTP/1 connection; no redirects or detached driver.
    pub async fn reminder_request(
        self,
        session: &str,
        method: hyper::Method,
        path: &str,
        body: Vec<u8>,
    ) -> Result<HttpResponse, HttpError> {
        if !path.starts_with("/api/v1/desktop-reminders/") {
            return Err(HttpError::BeforeSend);
        }
        self.send_json_request(session, method, path, body).await
    }

    /// Bounded loopback HTTP/1 request restricted to pane status, extensions, and plugin-operations APIs.
    pub async fn api_request(
        self,
        session: &str,
        method: hyper::Method,
        path: &str,
        body: Vec<u8>,
    ) -> Result<HttpResponse, HttpError> {
        if !is_allowed_api_path(path) {
            return Err(HttpError::BeforeSend);
        }
        self.send_json_request(session, method, path, body).await
    }

    pub async fn api_get(self, session: &str, path: &str) -> Result<HttpResponse, HttpError> {
        self.api_request(session, hyper::Method::GET, path, Vec::new())
            .await
    }

    pub async fn api_post(
        self,
        session: &str,
        path: &str,
        body: Vec<u8>,
    ) -> Result<HttpResponse, HttpError> {
        self.api_request(session, hyper::Method::POST, path, body)
            .await
    }

    /// Bounded loopback HTTP/1 resize request fenced to an exact `(pane_id, run_id, connection_id)`.
    #[allow(clippy::too_many_arguments)]
    pub async fn pane_resize(
        self,
        session: &str,
        pane_id: Uuid,
        run_id: Uuid,
        connection_id: Uuid,
        cols: u16,
        rows: u16,
        pixel_width: u16,
        pixel_height: u16,
    ) -> Result<HttpResponse, HttpError> {
        if pane_id.is_nil() || run_id.is_nil() || connection_id.is_nil() || cols < 2 || rows == 0 {
            return Err(HttpError::BeforeSend);
        }
        let path = format!("/api/v1/panes/{pane_id}/resize");
        let body = format!(
            "{{\"cols\":{cols},\"rows\":{rows},\"pixel_width\":{pixel_width},\"pixel_height\":{pixel_height}}}"
        )
        .into_bytes();
        self.send_json_request_with_headers(
            session,
            hyper::Method::POST,
            &path,
            body,
            &[
                ("soda-run-id", run_id.to_string()),
                ("soda-connection-id", connection_id.to_string()),
            ],
        )
        .await
    }

    /// Bounded loopback HTTP/1 upload of a PNG clipboard image fenced to `(pane_id, run_id, connection_id)`.
    pub async fn pane_upload_clipboard_image(
        self,
        session: &str,
        pane_id: Uuid,
        run_id: Uuid,
        connection_id: Uuid,
        png_bytes: Vec<u8>,
    ) -> Result<HttpResponse, HttpError> {
        if pane_id.is_nil()
            || run_id.is_nil()
            || connection_id.is_nil()
            || png_bytes.is_empty()
            || png_bytes.len() > 16 * 1024 * 1024
        {
            return Err(HttpError::BeforeSend);
        }
        let path = format!("/api/v1/panes/{pane_id}/clipboard-image");
        self.send_binary_request_with_headers(
            session,
            hyper::Method::POST,
            &path,
            "image/png",
            png_bytes,
            &[
                ("soda-run-id", run_id.to_string()),
                ("soda-connection-id", connection_id.to_string()),
            ],
        )
        .await
    }

    /// Bounded loopback HTTP/1 upload of a dropped file fenced to `(pane_id, run_id, connection_id)`.
    pub async fn pane_upload_dropped_file(
        self,
        session: &str,
        pane_id: Uuid,
        run_id: Uuid,
        connection_id: Uuid,
        encoded_name_b64url: String,
        bytes: Vec<u8>,
    ) -> Result<HttpResponse, HttpError> {
        if pane_id.is_nil()
            || run_id.is_nil()
            || connection_id.is_nil()
            || encoded_name_b64url.is_empty()
            || bytes.len() > 16 * 1024 * 1024
        {
            return Err(HttpError::BeforeSend);
        }
        let path = format!("/api/v1/panes/{pane_id}/dropped-file");
        let len_str = bytes.len().to_string();
        self.send_binary_request_with_headers(
            session,
            hyper::Method::POST,
            &path,
            "application/octet-stream",
            bytes,
            &[
                ("soda-run-id", run_id.to_string()),
                ("soda-connection-id", connection_id.to_string()),
                ("soda-file-name", encoded_name_b64url),
                ("soda-file-length", len_str),
            ],
        )
        .await
    }

    async fn send_binary_request_with_headers(
        self,
        session: &str,
        method: hyper::Method,
        path: &str,
        content_type: &str,
        body: Vec<u8>,
        extra_headers: &[(&str, String)],
    ) -> Result<HttpResponse, HttpError> {
        if validate_session(session).is_err() {
            return Err(HttpError::Unauthorized);
        }
        if path.chars().any(|c| matches!(c, '\r' | '\n' | '?' | '#'))
            || body.len() > 16 * 1024 * 1024
        {
            return Err(HttpError::BeforeSend);
        }
        let host = self.0.to_string();
        let mut builder = Request::builder()
            .method(method)
            .uri(path)
            .header(header::HOST, &host)
            .header(header::COOKIE, format!("soda_rust_session={session}"))
            .header(header::ORIGIN, format!("http://{host}"))
            .header(header::CONNECTION, "close")
            .header(header::CONTENT_TYPE, content_type)
            .header(header::CONTENT_LENGTH, body.len().to_string());
        for (name, value) in extra_headers {
            builder = builder.header(*name, value.as_str());
        }
        let request = builder
            .body(Full::new(Bytes::from(body)))
            .map_err(|_| HttpError::BeforeSend)?;
        let deadline = Instant::now() + Duration::from_secs(15);
        let stream = tokio::time::timeout_at(deadline, TcpStream::connect(self.0))
            .await
            .map_err(|_| HttpError::BeforeSend)?
            .map_err(|_| HttpError::BeforeSend)?;
        let (mut sender, connection) =
            tokio::time::timeout_at(deadline, http1::handshake(TokioIo::new(stream)))
                .await
                .map_err(|_| HttpError::BeforeSend)?
                .map_err(|_| HttpError::BeforeSend)?;
        let exchange = async move {
            let mut response = sender
                .send_request(request)
                .await
                .map_err(|_| HttpError::Unknown)?;
            let status = response.status();
            if matches!(status, StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN) {
                return Err(HttpError::Unauthorized);
            }
            let mut bytes = Vec::new();
            while let Some(frame) = response.body_mut().frame().await {
                let frame = frame.map_err(|_| HttpError::Unknown)?;
                if let Some(data) = frame.data_ref() {
                    if data.len() > 64 * 1024 - bytes.len() {
                        return Err(HttpError::Unknown);
                    }
                    bytes.extend_from_slice(data);
                }
            }
            Ok(HttpResponse {
                status,
                body: bytes,
            })
        };
        let drive = async move {
            tokio::pin!(exchange);
            tokio::select! {
                biased;
                result = &mut exchange => result,
                result = connection => {
                    result.map_err(|_| HttpError::Unknown)?;
                    exchange.await
                }
            }
        };
        let response = tokio::time::timeout_at(deadline, drive)
            .await
            .map_err(|_| HttpError::Unknown)??;
        if matches!(
            response.status,
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN
        ) {
            return Err(HttpError::Unauthorized);
        }
        Ok(response)
    }

    async fn send_json_request(
        self,
        session: &str,
        method: hyper::Method,
        path: &str,
        body: Vec<u8>,
    ) -> Result<HttpResponse, HttpError> {
        self.send_json_request_with_headers(session, method, path, body, &[])
            .await
    }

    async fn send_json_request_with_headers(
        self,
        session: &str,
        method: hyper::Method,
        path: &str,
        body: Vec<u8>,
        extra_headers: &[(&str, String)],
    ) -> Result<HttpResponse, HttpError> {
        if validate_session(session).is_err() {
            return Err(HttpError::Unauthorized);
        }
        if path.chars().any(|c| matches!(c, '\r' | '\n' | '?' | '#')) || body.len() > 64 * 1024 {
            return Err(HttpError::BeforeSend);
        }
        let host = self.0.to_string();
        let mut builder = Request::builder()
            .method(method)
            .uri(path)
            .header(header::HOST, &host)
            .header(header::COOKIE, format!("soda_rust_session={session}"))
            .header(header::ORIGIN, format!("http://{host}"))
            .header(header::CONNECTION, "close");
        if !body.is_empty() {
            builder = builder.header(header::CONTENT_TYPE, "application/json");
        }
        for (name, value) in extra_headers {
            builder = builder.header(*name, value.as_str());
        }
        let request = builder
            .body(Full::new(Bytes::from(body)))
            .map_err(|_| HttpError::BeforeSend)?;
        let deadline = Instant::now() + Duration::from_secs(5);
        let stream = tokio::time::timeout_at(deadline, TcpStream::connect(self.0))
            .await
            .map_err(|_| HttpError::BeforeSend)?
            .map_err(|_| HttpError::BeforeSend)?;
        let (mut sender, connection) =
            tokio::time::timeout_at(deadline, http1::handshake(TokioIo::new(stream)))
                .await
                .map_err(|_| HttpError::BeforeSend)?
                .map_err(|_| HttpError::BeforeSend)?;
        let exchange = async move {
            let mut response = sender
                .send_request(request)
                .await
                .map_err(|_| HttpError::Unknown)?;
            let status = response.status();
            if matches!(status, StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN) {
                return Err(HttpError::Unauthorized);
            }
            let mut bytes = Vec::new();
            while let Some(frame) = response.body_mut().frame().await {
                let frame = frame.map_err(|_| HttpError::Unknown)?;
                if let Some(data) = frame.data_ref() {
                    if data.len() > 4 * 1024 * 1024 - bytes.len() {
                        return Err(HttpError::Unknown);
                    }
                    bytes.extend_from_slice(data);
                }
            }
            Ok(HttpResponse {
                status,
                body: bytes,
            })
        };
        let drive = async move {
            tokio::pin!(exchange);
            tokio::select! {
                biased;
                result = &mut exchange => result,
                result = connection => {
                    result.map_err(|_| HttpError::Unknown)?;
                    exchange.await
                }
            }
        };
        let response = tokio::time::timeout_at(deadline, drive)
            .await
            .map_err(|_| HttpError::Unknown)??;
        if matches!(
            response.status,
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN
        ) {
            return Err(HttpError::Unauthorized);
        }
        Ok(response)
    }
    pub fn parse(url: &str) -> Result<Self, Error> {
        let address = url.strip_prefix("http://").ok_or(Error::Address)?;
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

    pub fn address(self) -> SocketAddr {
        self.0
    }

    pub async fn open(self, session: &str) -> Result<WebSocket, Error> {
        self.open_via(session, async {
            TcpStream::connect(self.0)
                .await
                .map_err(|_| Error::Transport)
        })
        .await
    }

    pub async fn open_via<S>(
        self,
        session: &str,
        connecting: impl Future<Output = Result<S, Error>>,
    ) -> Result<WebSocket, Error>
    where
        S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    {
        validate_session(session)?;
        before_deadline(
            Instant::now() + CONNECT_TIME,
            self.upgrade(session, connecting, None),
        )
        .await
        .ok_or(Error::Transport)?
        .map_err(|error| match error {
            MachineUpgradeError::Connection(error) => error,
            MachineUpgradeError::Changed | MachineUpgradeError::Unavailable => Error::Protocol,
        })
    }

    pub async fn open_machine_via<S>(
        self,
        session: &str,
        route: MachineRoute,
        connecting: impl Future<Output = Result<S, Error>>,
    ) -> Result<WebSocket, MachineUpgradeError>
    where
        S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    {
        validate_session(session)?;
        before_deadline(
            Instant::now() + CONNECT_TIME,
            self.upgrade(session, connecting, Some(route)),
        )
        .await
        .ok_or(MachineUpgradeError::Connection(Error::Transport))?
    }

    async fn upgrade<S>(
        self,
        session: &str,
        connecting: impl Future<Output = Result<S, Error>>,
        route: Option<MachineRoute>,
    ) -> Result<WebSocket, MachineUpgradeError>
    where
        S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    {
        let key = generate_key();
        let host = self.0.to_string();
        let path = route.map_or_else(
            || "/api/v1/ws".to_owned(),
            |route| {
                format!(
                    "/api/v1/machine-channels/{}/ws/{}",
                    route.scope_id, route.physical_connection_id
                )
            },
        );
        let request = Request::get(path)
            .header(header::HOST, &host)
            .header(header::COOKIE, format!("soda_rust_session={session}"))
            .header(header::ORIGIN, format!("http://{host}"))
            .header(header::CONNECTION, "Upgrade")
            .header(header::UPGRADE, "websocket")
            .header(header::SEC_WEBSOCKET_VERSION, "13")
            .header(header::SEC_WEBSOCKET_PROTOCOL, PROTOCOL)
            .header(header::SEC_WEBSOCKET_KEY, &key)
            .body(Empty::<Bytes>::new())
            .map_err(|_| Error::Protocol)?;
        let stream = connecting.await?;
        let (mut sender, connection) = http1::handshake(TokioIo::new(stream))
            .await
            .map_err(|_| Error::Transport)?;
        let exchange =
            async {
                let response = sender
                    .send_request(request)
                    .await
                    .map_err(|_| Error::Transport)?;
                if matches!(
                    response.status(),
                    StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN
                ) {
                    return Err(Error::Unauthorized.into());
                }
                if response.status() == StatusCode::CONFLICT {
                    return Err(MachineUpgradeError::Changed);
                }
                if response.status() == StatusCode::SERVICE_UNAVAILABLE {
                    return Err(MachineUpgradeError::Unavailable);
                }
                if response.status() != StatusCode::SWITCHING_PROTOCOLS
                    || !accepted_upgrade(response.headers(), &key)
                {
                    return Err(Error::Protocol.into());
                }
                let upgraded = hyper::upgrade::on(response)
                    .await
                    .map_err(|_| Error::Transport)?;
                let config = WebSocketConfig::default()
                    .max_message_size(Some(MESSAGE_BYTES))
                    .max_frame_size(Some(MESSAGE_BYTES));
                Ok(WebSocketStream::from_raw_socket(
                    TokioIo::new(upgraded),
                    Role::Client,
                    Some(config),
                )
                .await)
            };
        // Drive the HTTP upgrade in this future, so cancellation has no
        // detached handshake task holding the socket.
        tokio::pin!(exchange);
        tokio::select! {
            biased;
            result = &mut exchange => result,
            result = connection.with_upgrades() => {
                result.map_err(|_| Error::Transport)?;
                exchange.await
            }
        }
    }
}

pub fn validate_session(session: &str) -> Result<(), Error> {
    if session.len() != 43
        || !session
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-_".contains(&byte))
    {
        return Err(Error::Unauthorized);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::{SinkExt, StreamExt};
    use tokio::{io::AsyncReadExt, net::TcpListener, time::timeout};
    use tokio_tungstenite::tungstenite::{
        Message,
        handshake::server::{Request, Response},
    };

    const SESSION: &str = "Abcdefghijklmnopqrstuvwxyz0123456789_-_-_-X";

    #[test]
    fn accepts_only_numeric_loopback_and_safe_session_bytes() {
        assert!(Loopback::parse("http://127.0.0.2:4021").is_ok());
        assert!(Loopback::parse("http://[::1]:4021/").is_ok());
        for url in [
            "http://localhost:4021",
            "http://127.0.0.1:0",
            "http://127.0.0.1:4021/app",
            "https://127.0.0.1:4021",
            "http://192.0.2.1:4021",
            "http://[::]:4021",
        ] {
            assert!(matches!(Loopback::parse(url), Err(Error::Address)), "{url}");
        }
        assert!(validate_session(SESSION).is_ok());
        assert_eq!(
            validate_session(&SESSION.replace('X', ";")),
            Err(Error::Unauthorized)
        );
    }

    #[test]
    fn machine_route_rejects_nil_ids() {
        let id = Uuid::from_u128(1);
        assert!(MachineRoute::new(Uuid::nil(), id).is_err());
        assert!(MachineRoute::new(id, Uuid::nil()).is_err());
        assert!(MachineRoute::new(id, id).is_ok());
    }

    #[tokio::test]
    async fn reminder_http_sends_cookie_and_origin_without_following_redirects() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let endpoint = Loopback::parse(&format!("http://{address}")).unwrap();
        let server = async {
            let (mut peer, _) = listener.accept().await.unwrap();
            let mut data = Vec::new();
            while !data.ends_with(b"\r\n\r\n") {
                data.push(peer.read_u8().await.unwrap());
            }
            let request = String::from_utf8(data).unwrap().to_lowercase();
            assert!(request.starts_with("get /api/v1/desktop-reminders/"));
            assert!(request.contains(&format!("origin: http://{address}")));
            assert!(request.contains(&format!(
                "cookie: soda_rust_session={}",
                SESSION.to_lowercase()
            )));
            peer.write_all(b"HTTP/1.1 302 Found\r\nLocation: http://example.invalid/\r\nContent-Length: 0\r\n\r\n").await.unwrap();
        };
        let client = async {
            let response = endpoint
                .reminder_request(
                    SESSION,
                    HttpMethod::GET,
                    "/api/v1/desktop-reminders/00000000-0000-4000-8000-000000000001",
                    vec![],
                )
                .await
                .unwrap();
            assert_eq!(response.status, StatusCode::FOUND);
        };
        tokio::join!(server, client);
    }

    #[tokio::test]
    async fn reminder_http_reports_lost_response_as_unknown() {
        use tokio::io::AsyncReadExt;
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let endpoint = Loopback::parse(&format!("http://{address}")).unwrap();
        let server = async {
            let (mut peer, _) = listener.accept().await.unwrap();
            let mut bytes = Vec::new();
            while !bytes.ends_with(b"\r\n\r\n") {
                bytes.push(peer.read_u8().await.unwrap());
            }
            drop(peer);
        };
        let client = async {
            let result = endpoint.reminder_request(SESSION, HttpMethod::DELETE, "/api/v1/desktop-reminders/00000000-0000-4000-8000-000000000001/reservations/00000000-0000-4000-8000-000000000002", vec![]).await;
            assert!(matches!(result, Err(HttpError::Unknown)));
        };
        tokio::join!(server, client);
    }

    #[tokio::test]
    async fn machine_upgrade_uses_bound_scope_and_physical_connection() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let host = listener.local_addr().unwrap();
        let endpoint = Loopback::parse(&format!("http://{host}")).unwrap();
        let route = MachineRoute::new(Uuid::from_u128(11), Uuid::from_u128(12)).unwrap();
        let server = async {
            let (peer, _) = listener.accept().await.unwrap();
            let _socket =
                tokio_tungstenite::accept_hdr_async(peer, |req: &Request, mut res: Response| {
                    assert_eq!(
                        req.uri().path(),
                        format!(
                            "/api/v1/machine-channels/{}/ws/{}",
                            route.scope_id, route.physical_connection_id
                        )
                    );
                    res.headers_mut().insert(
                        header::SEC_WEBSOCKET_PROTOCOL,
                        header::HeaderValue::from_static(PROTOCOL),
                    );
                    Ok(res)
                })
                .await
                .unwrap();
        };
        let client = async {
            endpoint
                .open_machine_via(SESSION, route, async {
                    TcpStream::connect(host).await.map_err(|_| Error::Transport)
                })
                .await
                .unwrap();
        };
        timeout(Duration::from_secs(3), async {
            tokio::join!(server, client);
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn authenticated_upgrade_exchanges_frames_over_the_owned_connection() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let host = listener.local_addr().unwrap();
        let endpoint = Loopback::parse(&format!("http://{host}")).unwrap();
        let server = async {
            let (peer, _) = listener.accept().await.unwrap();
            let mut socket =
                tokio_tungstenite::accept_hdr_async(peer, |req: &Request, mut res: Response| {
                    assert_eq!(req.uri().path(), "/api/v1/ws");
                    assert_eq!(req.headers()[header::ORIGIN], format!("http://{host}"));
                    assert_eq!(
                        req.headers()[header::COOKIE],
                        format!("soda_rust_session={SESSION}")
                    );
                    assert_eq!(req.headers()[header::SEC_WEBSOCKET_PROTOCOL], PROTOCOL);
                    res.headers_mut().insert(
                        header::SEC_WEBSOCKET_PROTOCOL,
                        header::HeaderValue::from_static(PROTOCOL),
                    );
                    Ok(res)
                })
                .await
                .unwrap();
            socket.send(Message::Text("ready".into())).await.unwrap();
        };
        let client = async {
            let mut socket = endpoint.open(SESSION).await.unwrap();
            assert_eq!(
                socket.next().await.unwrap().unwrap(),
                Message::Text("ready".into())
            );
        };
        timeout(Duration::from_secs(3), async {
            tokio::join!(server, client);
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn dropping_an_inflight_upgrade_closes_the_real_tcp_stream() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let endpoint = Loopback::parse(&format!("http://{address}")).unwrap();
        let mut opening = Box::pin(endpoint.open(SESSION));
        let receive = async {
            let (mut peer, _) = listener.accept().await.unwrap();
            let mut received = Vec::new();
            while !received.ends_with(b"\r\n\r\n") {
                assert!(received.len() < 4096);
                received.push(peer.read_u8().await.unwrap());
            }
            peer
        };
        let mut peer = tokio::select! {
            result = &mut opening => panic!("still awaiting upgrade (err={:?})", result.err()),
            connection = timeout(Duration::from_secs(3), receive) => connection.unwrap(),
        };
        drop(opening);
        assert_eq!(
            timeout(Duration::from_secs(1), peer.read_u8())
                .await
                .unwrap()
                .unwrap_err()
                .kind(),
            std::io::ErrorKind::UnexpectedEof
        );
    }

    #[test]
    fn api_path_allowlist_accepts_only_scoped_endpoints() {
        assert!(is_allowed_api_path("/api/v1/extensions"));
        assert!(is_allowed_api_path("/api/v1/extension-notices"));
        assert!(is_allowed_api_path(
            "/api/v1/extension-notices/confirm-open"
        ));
        assert!(is_allowed_api_path("/api/v1/plugin-operations/list"));
        assert!(is_allowed_api_path("/api/v1/plugin-operations/call"));
        assert!(is_allowed_api_path("/api/v1/plugin-operations/operation"));
        assert!(is_allowed_api_path(
            "/api/v1/panes/11111111-1111-4111-8111-111111111111/status"
        ));
        assert!(!is_allowed_api_path("/api/v1/panes/not-a-uuid/status"));
        assert!(!is_allowed_api_path("/api/v1/auth/login"));
        assert!(!is_allowed_api_path("/api/v1/extensions?reload=1"));
        assert!(!is_allowed_api_path("/api/v1/plugin-operations/other"));
    }
}

fn is_allowed_api_path(path: &str) -> bool {
    if matches!(
        path,
        "/api/v1/extensions"
            | "/api/v1/extension-notices"
            | "/api/v1/extension-notices/confirm-open"
            | "/api/v1/plugin-operations/list"
            | "/api/v1/plugin-operations/call"
            | "/api/v1/plugin-operations/operation"
    ) {
        return true;
    }
    if let Some(rest) = path.strip_prefix("/api/v1/panes/")
        && let Some(id) = rest.strip_suffix("/status")
    {
        return uuid::Uuid::parse_str(id).is_ok_and(|u| !u.is_nil() && u.to_string() == id);
    }
    false
}
