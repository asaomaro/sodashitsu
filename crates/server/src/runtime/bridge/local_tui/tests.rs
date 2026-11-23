use super::*;
use crate::{
    auth::Command,
    runtime::{auth_command, bridge::endpoint::Located, http::AgentHttpFixture},
};
use sodashitsu_protocol::local_tui::BOOTSTRAP_HEADER_BYTES;
use tokio_tungstenite::tungstenite::{client::IntoClientRequest, http::header};

async fn scope(fixture: &AgentHttpFixture) -> Scope {
    let located = Located::read(fixture.config.state_dir.clone())
        .await
        .unwrap();
    Scope {
        instance: located.record.instance(),
        device: located.root.identity.device,
        inode: located.root.identity.inode,
    }
}

async fn dial(scope: Scope) -> UnixStream {
    let address =
        std::os::unix::net::SocketAddr::from_abstract_name(socket_name(scope.instance)).unwrap();
    timeout(DEADLINE, UnixStream::connect_addr(&address.into()))
        .await
        .unwrap()
        .unwrap()
}

async fn request(endpoint: Scope, scope: Scope, operation: Operation) -> UnixStream {
    let mut stream = dial(endpoint).await;
    stream
        .write_all(&Request { scope, operation }.encode())
        .await
        .unwrap();
    stream
}

async fn bootstrap(stream: &mut UnixStream) -> (SocketAddr, Secret) {
    let mut head = [0; BOOTSTRAP_HEADER_BYTES];
    timeout(DEADLINE, stream.read_exact(&mut head))
        .await
        .unwrap()
        .unwrap();
    let mut reply = head.to_vec();
    reply.resize(head.len() + Bootstrap::body_len(head).unwrap(), 0);
    timeout(DEADLINE, stream.read_exact(&mut reply[head.len()..]))
        .await
        .unwrap()
        .unwrap();
    let reply = Bootstrap::decode(&reply).unwrap();
    (reply.address, Secret::parse(reply.session).unwrap())
}

async fn http_stream(scope: Scope) -> UnixStream {
    let mut stream = request(scope, scope, Operation::Http).await;
    assert_eq!(
        timeout(DEADLINE, stream.read_u8()).await.unwrap().unwrap(),
        ACCEPTED
    );
    stream
}

#[tokio::test]
async fn private_local_tui_matches_the_actual_root_and_reuses_session_revocation() {
    let fixture = AgentHttpFixture::new().await;
    let scope = scope(&fixture).await;
    for operation in [Operation::IssueSession, Operation::Http] {
        for wrong in [
            Scope {
                inode: scope.inode ^ 1,
                ..scope
            },
            Scope {
                instance: Uuid::from_u128(scope.instance.as_u128() ^ 1),
                ..scope
            },
        ] {
            let mut denied = request(scope, wrong, operation).await;
            assert!(timeout(DEADLINE, denied.read_u8()).await.unwrap().is_err());
        }
    }
    let mut control = request(scope, scope, Operation::IssueSession).await;
    let (address, session) = bootstrap(&mut control).await;
    assert_eq!(address, fixture.server.address());
    control.write_u8(ACCEPTED).await.unwrap();

    let get_session = async |expected: &[u8]| {
        let mut connection = http_stream(scope).await;
        // Only the fixture writes its credential, over the verified Unix stream.
        let query = format!(
            "GET /api/v1/session HTTP/1.1\r\nHost: {address}\r\nOrigin: http://{address}\r\nCookie: soda_rust_session={}\r\nConnection: close\r\n\r\n",
            session.expose(),
        );
        connection.write_all(query.as_bytes()).await.unwrap();
        let mut reply = Vec::new();
        timeout(DEADLINE, connection.read_to_end(&mut reply))
            .await
            .unwrap()
            .unwrap();
        let status = reply
            .split(|byte| *byte == b'\r')
            .next()
            .unwrap_or_default();
        assert!(
            status.starts_with(expected),
            "unexpected status {:?}",
            String::from_utf8_lossy(status)
        );
    };
    get_session(b"HTTP/1.1 200").await;
    auth_command(&fixture.server.shared.auth, Command::ResetToken)
        .await
        .unwrap();
    assert!(timeout(DEADLINE, control.read_u8()).await.unwrap().is_err());
    get_session(b"HTTP/1.1 401").await;
    fixture.finish().await;
}

#[tokio::test]
async fn private_local_tui_revokes_an_acknowledged_grant_on_socket_close() {
    let fixture = AgentHttpFixture::new().await;
    let scope = scope(&fixture).await;
    let before = std::fs::read(fixture.config.state_dir.join("auth.json")).unwrap();
    let mut stream = request(scope, scope, Operation::IssueSession).await;
    let (_, session) = bootstrap(&mut stream).await;
    stream.write_u8(ACCEPTED).await.unwrap();
    assert!(fixture.server.shared.auth.verify_session(Some(&session)));
    stream.shutdown().await.unwrap();
    assert!(timeout(DEADLINE, stream.read_u8()).await.unwrap().is_err());
    assert!(!fixture.server.shared.auth.verify_session(Some(&session)));
    assert_eq!(
        std::fs::read(fixture.config.state_dir.join("auth.json")).unwrap(),
        before
    );
    fixture.finish().await;
}

#[tokio::test]
async fn private_local_tui_revokes_a_reply_without_receipt() {
    let fixture = AgentHttpFixture::new().await;
    let scope = scope(&fixture).await;
    let mut stream = request(scope, scope, Operation::IssueSession).await;
    let (_, session) = bootstrap(&mut stream).await;
    assert!(fixture.server.shared.auth.verify_session(Some(&session)));
    stream.shutdown().await.unwrap();
    assert!(timeout(DEADLINE, stream.read_u8()).await.unwrap().is_err());
    assert!(!fixture.server.shared.auth.verify_session(Some(&session)));
    fixture.finish().await;
}

#[tokio::test]
async fn private_local_tui_bounds_held_grants_independently_of_http() {
    let fixture = AgentHttpFixture::new().await;
    let scope = scope(&fixture).await;
    let mut leases = Vec::new();
    for _ in 0..CONNECTIONS {
        let mut lease = request(scope, scope, Operation::IssueSession).await;
        let (_, secret) = bootstrap(&mut lease).await;
        lease.write_u8(ACCEPTED).await.unwrap();
        leases.push((lease, secret));
    }
    let mut excess = request(scope, scope, Operation::IssueSession).await;
    assert!(timeout(DEADLINE, excess.read_u8()).await.unwrap().is_err());
    let http_connection = http_stream(scope).await;
    let (mut lease, old) = leases.pop().unwrap();
    lease.shutdown().await.unwrap();
    assert!(timeout(DEADLINE, lease.read_u8()).await.unwrap().is_err());
    assert!(!fixture.server.shared.auth.verify_session(Some(&old)));
    let mut next = request(scope, scope, Operation::IssueSession).await;
    let (_, new) = bootstrap(&mut next).await;
    assert!(fixture.server.shared.auth.verify_session(Some(&new)));
    drop(http_connection);
    drop(next);
    drop(leases);
    fixture.finish().await;
}

#[tokio::test]
async fn private_local_tui_retains_its_slot_after_websocket_upgrade() {
    let fixture = AgentHttpFixture::new().await;
    let scope = scope(&fixture).await;
    let mut bootstrap_stream = request(scope, scope, Operation::IssueSession).await;
    let (address, session) = bootstrap(&mut bootstrap_stream).await;
    bootstrap_stream.write_u8(ACCEPTED).await.unwrap();

    let mut upgrade = format!("ws://{address}/api/v1/ws")
        .into_client_request()
        .unwrap();
    let headers = upgrade.headers_mut();
    headers.insert(header::ORIGIN, format!("http://{address}").parse().unwrap());
    headers.insert(
        header::SEC_WEBSOCKET_PROTOCOL,
        sodashitsu_management_client::PROTOCOL.parse().unwrap(),
    );
    headers.insert(
        header::COOKIE,
        format!("soda_rust_session={}", session.expose())
            .parse()
            .unwrap(),
    );
    let stream = http_stream(scope).await;
    let (socket, _) = timeout(DEADLINE, tokio_tungstenite::client_async(upgrade, stream))
        .await
        .unwrap()
        .unwrap();

    let mut open = Vec::new();
    for _ in 1..CONNECTIONS {
        open.push(http_stream(scope).await);
    }
    let mut rejected = dial(scope).await;
    let _ = rejected
        .write_all(
            &Request {
                scope,
                operation: Operation::Http,
            }
            .encode(),
        )
        .await;
    assert!(
        timeout(DEADLINE, rejected.read_u8())
            .await
            .unwrap()
            .is_err()
    );
    drop(socket);
    drop(open);
    fixture.finish().await;
    assert!(
        timeout(DEADLINE, bootstrap_stream.read_u8())
            .await
            .unwrap()
            .is_err()
    );
}
