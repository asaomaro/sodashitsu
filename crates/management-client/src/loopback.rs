//! Numeric local connections to the current management WebSocket.
use super::{MESSAGE_BYTES, PROTOCOL, accepted_upgrade, before_deadline};
use http_body_util::Empty;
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

impl Loopback {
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
}
