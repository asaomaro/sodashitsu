//! Client-side kernel and runtime identity checks for the private terminal listener.
use crate::loopback::Error;
use sodashitsu_protocol::local_tui::{ACCEPTED, Operation, Request, Scope, socket_name};
use std::{os::linux::net::SocketAddrExt, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::UnixStream,
    time::timeout,
};

#[derive(Clone, Copy)]
pub struct LocalSocket {
    scope: Scope,
    uid: u32,
}

impl LocalSocket {
    pub fn new(scope: Scope, uid: u32) -> Self {
        Self { scope, uid }
    }

    pub async fn begin_session(self) -> Result<UnixStream, Error> {
        self.connect(Operation::IssueSession).await
    }

    pub async fn http(self) -> Result<UnixStream, Error> {
        self.connect(Operation::Http).await
    }

    async fn connect(self, operation: Operation) -> Result<UnixStream, Error> {
        timeout(Duration::from_secs(5), async {
            let address = std::os::unix::net::SocketAddr::from_abstract_name(socket_name(
                self.scope.instance,
            ))
            .map_err(|_| Error::Address)?;
            let mut stream = UnixStream::connect_addr(&address.into())
                .await
                .map_err(|_| Error::Transport)?;
            let peer = stream.peer_cred().map_err(|_| Error::Unauthorized)?;
            if peer.uid() != self.uid {
                return Err(Error::Unauthorized);
            }
            stream
                .write_all(
                    &Request {
                        scope: self.scope,
                        operation,
                    }
                    .encode(),
                )
                .await
                .map_err(|_| Error::Transport)?;
            if operation == Operation::Http
                && stream.read_u8().await.map_err(|_| Error::Transport)? != ACCEPTED
            {
                return Err(Error::Protocol);
            }
            Ok(stream)
        })
        .await
        .map_err(|_| Error::Transport)?
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sodashitsu_domain::new_id;
    use sodashitsu_protocol::local_tui::REQUEST_BYTES;
    use tokio::net::UnixListener;

    fn listener() -> (Scope, u32, UnixListener) {
        let scope = Scope {
            instance: new_id().unwrap(),
            device: 91,
            inode: 17,
        };
        let (stream, _) = UnixStream::pair().unwrap();
        let uid = stream.peer_cred().unwrap().uid();
        let address =
            std::os::unix::net::SocketAddr::from_abstract_name(socket_name(scope.instance))
                .unwrap();
        let listener = UnixListener::bind_addr(&address.into()).unwrap();
        (scope, uid, listener)
    }

    #[tokio::test]
    async fn rejects_an_unowned_peer_before_sending_even_the_control_request() {
        let (scope, uid, listener) = listener();
        let server = async {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut bytes = Vec::new();
            stream.read_to_end(&mut bytes).await.unwrap();
            assert!(bytes.is_empty());
        };
        let client = async {
            let socket = LocalSocket::new(scope, uid ^ 1);
            assert!(matches!(
                socket.begin_session().await,
                Err(Error::Unauthorized)
            ));
        };
        timeout(Duration::from_secs(2), async {
            tokio::join!(server, client)
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn never_exposes_a_stream_to_http_until_the_peer_confirms_the_scope() {
        let (scope, uid, listener) = listener();
        let server = async {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut bytes = [0; REQUEST_BYTES];
            stream.read_exact(&mut bytes).await.unwrap();
            assert_eq!(
                Request::decode(&bytes),
                Some(Request {
                    scope,
                    operation: Operation::Http
                })
            );
            stream.write_u8(0).await.unwrap();
            let mut remainder = Vec::new();
            stream.read_to_end(&mut remainder).await.unwrap();
            assert!(remainder.is_empty());
        };
        let client = async {
            assert!(matches!(
                LocalSocket::new(scope, uid).http().await,
                Err(Error::Protocol)
            ));
        };
        timeout(Duration::from_secs(2), async {
            tokio::join!(server, client)
        })
        .await
        .unwrap();
    }
}
