//! Actual private root/kernel peer, current Auth/Hub, and Unix mux fixtures.
use super::*;
use crate::runtime::{Error, Shared, http::AgentHttpFixture};
use sodashitsu_machines::{
    control::{ChannelKind, Control, ErrorCode, Role},
    wire::{Decoder, Encoder},
};
use std::sync::Arc;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{UnixListener, UnixStream},
    task::JoinHandle,
};
use uuid::Uuid;
fn id() -> Uuid {
    sodashitsu_domain::new_id().unwrap()
}
pub(super) struct Fixture {
    pub(super) f: AgentHttpFixture,
    pub(super) realms: realm::Realms,
    instance: Uuid,
    listener: UnixListener,
    published: endpoint::Published,
}
pub(super) struct Peer {
    pub(super) proof: peer::VerifiedUnixPeer,
    pub(super) lifetime: peer::Lifetime,
    a: UnixStream,
    b: UnixStream,
}
impl Fixture {
    pub(super) async fn new() -> Self {
        let f = AgentHttpFixture::new().await;
        let instance = id();
        let (listener, published) = endpoint::bind(f.server.shared.files.clone(), instance)
            .await
            .unwrap();
        let realms = realm::Realms::new(f.server.shared.clone(), instance).unwrap();
        Self {
            f,
            realms,
            instance,
            listener,
            published,
        }
    }
    pub(super) fn shared(&self) -> Arc<Shared> {
        self.f.server.shared.clone()
    }
    pub(super) async fn peer(&self) -> Peer {
        let located = endpoint::Located::read(self.f.config.state_dir.clone())
            .await
            .unwrap();
        let (b, a) = tokio::join!(self.listener.accept(), located.connect());
        let (b, _) = b.unwrap();
        let a = a.unwrap();
        let root = self.published.current_root().await.unwrap();
        let (proof, lifetime) =
            peer::authenticate(&b, &root, self.instance, self.instance).unwrap();
        Peer {
            proof,
            lifetime,
            a,
            b,
        }
    }
    pub(super) async fn finish(self) {
        self.realms.prune_for_test();
        self.published.cleanup().await.unwrap();
        drop(self.realms);
        drop(self.published);
        drop(self.listener);
        self.f.finish().await;
    }
    async fn connection(&self) -> Connection {
        let Peer {
            proof,
            lifetime,
            mut a,
            mut b,
        } = self.peer().await;
        let nonce = id();
        let (mut ae, mut be) = (Encoder::new(), Encoder::new());
        let (mut ad, mut bd) = (Decoder::new(), Decoder::new());
        let attach = Control::Attach {
            expected_instance_id: self.instance,
        };
        io::write(
            &mut a,
            &mut ae,
            attach.kind(),
            nonce,
            &attach.encode().unwrap(),
        )
        .await
        .unwrap();
        let frame = io::read(&mut b, &mut bd).await.unwrap().unwrap();
        assert!(
            matches!(frame.control().unwrap(), Control::Attach { expected_instance_id } if expected_instance_id == self.instance)
        );
        let hello = Control::Hello {
            server_instance_id: self.instance,
            capabilities: sodashitsu_machines::control::CAPABILITIES
                .iter()
                .map(|s| (*s).to_owned())
                .collect(),
        };
        io::write(
            &mut b,
            &mut be,
            hello.kind(),
            nonce,
            &hello.encode().unwrap(),
        )
        .await
        .unwrap();
        assert!(
            matches!(io::read(&mut a, &mut ad).await.unwrap().unwrap().control().unwrap(), Control::Hello { server_instance_id, .. } if server_instance_id == self.instance)
        );
        let (handle, owner, events) = mux::start(Box::new(a), nonce, ad, ae).unwrap();
        let (bh, bo, br) = mux::start(Box::new(b), nonce, bd, be).unwrap();
        let (stop, shutdown) = tokio::sync::watch::channel(false);
        let server = tokio::spawn(link::run(
            self.shared(),
            self.realms.clone(),
            proof,
            lifetime,
            bh,
            bo,
            br,
            shutdown,
        ));
        Connection {
            handle,
            owner,
            events,
            server,
            _stop: stop,
        }
    }
}
struct Connection {
    _stop: tokio::sync::watch::Sender<bool>,
    handle: mux::Handle,
    owner: mux::Owner,
    events: tokio::sync::mpsc::Receiver<mux::Incoming>,
    server: JoinHandle<crate::runtime::Result<()>>,
}
impl Connection {
    async fn event(&mut self) -> mux::Incoming {
        tokio::time::timeout(std::time::Duration::from_secs(5), self.events.recv())
            .await
            .unwrap()
            .unwrap()
    }
    async fn realm(&mut self, role: Role) -> realm::Ready {
        let request = id();
        self.handle
            .send_link(&Control::RealmOpen {
                request_id: request,
                role,
            })
            .unwrap();
        let event = self.event().await;
        let Control::RealmReady {
            request_id,
            role,
            realm_id,
            resume_token,
            remaining_ms,
        } = event.control
        else {
            panic!("expected ready");
        };
        assert_eq!(request_id, request);
        event.completion.finish(Ok(()));
        realm::Ready {
            realm_id,
            role,
            token: resume_token,
            remaining_ms,
        }
    }
    async fn open(&mut self, realm: Uuid, kind: ChannelKind) -> super::stream::MuxStream {
        let channel = id();
        let request = id();
        let stream = self.handle.reserve(channel).unwrap();
        self.handle
            .send(
                channel,
                &Control::Open {
                    request_id: request,
                    realm_id: realm,
                    kind,
                },
            )
            .unwrap();
        let event = self.event().await;
        assert_eq!(event.channel_id, channel);
        assert!(matches!(event.control, Control::Opened { request_id } if request_id == request));
        self.handle.opened(channel).unwrap();
        event.completion.finish(Ok(()));
        stream
    }
    async fn http(&mut self, realm: Uuid, request: &str) -> Vec<u8> {
        let mut stream = self.open(realm, ChannelKind::Http).await;
        stream.write_all(request.as_bytes()).await.unwrap();
        stream.shutdown().await.unwrap();
        let mut bytes = Vec::new();
        tokio::time::timeout(
            std::time::Duration::from_secs(5),
            stream.read_to_end(&mut bytes),
        )
        .await
        .unwrap()
        .unwrap();
        bytes
    }
    async fn finish(mut self) {
        self.handle.stop();
        assert!(self.owner.wait().await.physical_joined);
        let result = tokio::time::timeout(std::time::Duration::from_secs(5), self.server)
            .await
            .unwrap()
            .unwrap();
        assert!(matches!(result, Err(Error::Closed)));
    }
}

#[tokio::test]
async fn actual_private_service_uses_current_bridge_actor_and_never_general_cookie() {
    let f = Fixture::new().await;
    let mut connection = f.connection().await;
    let ready = connection.realm(Role::TerminalClient).await;
    let response = connection
        .http(
            ready.realm_id,
            "GET /api/v1/state HTTP/1.1\r\nHost: machine.invalid\r\nConnection: close\r\n\r\n",
        )
        .await;
    let text = String::from_utf8(response).unwrap();
    assert!(text.starts_with("HTTP/1.1 200"), "{text}");
    assert!(text.contains(&f.f.workspace.to_string()));
    assert!(!text.to_lowercase().contains("set-cookie"));
    for request in [
        "GET /api/v1/state HTTP/1.1\r\nHost: machine.invalid\r\nCookie: soda=fake\r\n\r\n",
        "GET /api/v1/state HTTP/1.1\r\nHost: machine.invalid\r\nOrigin: http://machine.invalid\r\n\r\n",
        "GET /api/v1/state?x=1 HTTP/1.1\r\nHost: machine.invalid\r\n\r\n",
    ] {
        let response = connection.http(ready.realm_id, request).await;
        assert!(response.starts_with(b"HTTP/1.1 400"));
    }
    let cookie = {
        let entries = f.realms.secret_for_test(ready.realm_id);
        format!(
            "{}={}",
            f.shared().auth.cookies().as_str(),
            entries.expose()
        )
    };
    let response =
        f.f.client
            .get(format!("{}/api/v1/state", f.f.server.url()))
            .header("cookie", cookie)
            .send()
            .await
            .unwrap();
    assert_eq!(response.status(), 401);
    connection.finish().await;
    f.finish().await;
}

#[tokio::test]
async fn unsupported_private_providers_and_role_crossing_are_closed_before_service() {
    let f = Fixture::new().await;
    let mut connection = f.connection().await;
    let terminal = connection.realm(Role::TerminalClient).await;
    for (method, path) in [
        ("GET", "/api/v1/extensions"),
        ("POST", "/api/v1/login"),
        ("POST", "/api/v1/files/save"),
        ("POST", "/api/v1/work/bind"),
        ("GET", "/display-artifacts/abc"),
        ("GET", "/api/v1/machines"),
    ] {
        let response = connection
            .http(
                terminal.realm_id,
                &format!(
                    "{method} {path} HTTP/1.1\r\nHost: machine.invalid\r\nContent-Length: 0\r\n\r\n"
                ),
            )
            .await;
        assert!(response.starts_with(b"HTTP/1.1 404"));
    }
    let summary = connection.realm(Role::Summary).await;
    let channel = id();
    let request = id();
    let stream = connection.handle.reserve(channel).unwrap();
    connection
        .handle
        .send(
            channel,
            &Control::Open {
                request_id: request,
                realm_id: summary.realm_id,
                kind: ChannelKind::Http,
            },
        )
        .unwrap();
    let event = connection.event().await;
    assert!(
        matches!(event.control, Control::Error { request_id, code:ErrorCode::Unauthorized } if request_id == request)
    );
    connection.handle.rejected(channel).unwrap();
    event.completion.finish(Ok(()));
    drop(stream);
    let response = connection
        .http(
            terminal.realm_id,
            "GET /api/v1/state HTTP/1.1\r\nHost: machine.invalid\r\n\r\n",
        )
        .await;
    assert!(response.starts_with(b"HTTP/1.1 200"));
    connection.finish().await;
    f.finish().await;
}

#[tokio::test]
async fn actual_remote_ws_lease_fences_resize_and_returns_upgraded_io_permits_on_realm_close() {
    use futures_util::{SinkExt, StreamExt};
    use tokio_tungstenite::tungstenite::{Message, client::IntoClientRequest};
    let f = Fixture::new().await;
    let mut connection = f.connection().await;
    let realm = connection.realm(Role::TerminalClient).await;
    let before = f.shared().transport_slots.available_permits();
    let stream = connection.open(realm.realm_id, ChannelKind::Ws).await;
    let mut request = "ws://machine.invalid/api/v1/ws"
        .into_client_request()
        .unwrap();
    request
        .headers_mut()
        .insert("sec-websocket-protocol", "soda.v1".parse().unwrap());
    let (mut socket, response) = tokio_tungstenite::client_async(request, stream)
        .await
        .unwrap();
    assert_eq!(response.status(), 101);
    let welcome = socket.next().await.unwrap().unwrap().into_text().unwrap();
    let welcome: serde_json::Value = serde_json::from_str(&welcome).unwrap();
    assert_eq!(welcome["event"], "welcome");
    let ws_id = welcome["connection_id"].as_str().unwrap();
    assert_eq!(f.shared().transport_slots.available_permits(), before - 1);
    let body = r#"{"cols":91,"rows":31,"pixel_width":910,"pixel_height":620}"#;
    let request = format!(
        "POST /api/v1/panes/{}/resize HTTP/1.1\r\nHost: machine.invalid\r\nContent-Type: application/json\r\nSoda-Connection-Id: {ws_id}\r\nSoda-Run-Id: {}\r\nContent-Length: {}\r\n\r\n{body}",
        f.f.pane,
        f.f.run,
        body.len()
    );
    let response = connection.http(realm.realm_id, &request).await;
    assert!(
        response.starts_with(b"HTTP/1.1 200"),
        "{}",
        String::from_utf8_lossy(&response)
    );
    let forged = request.replace(ws_id, &id().to_string());
    let response = connection.http(realm.realm_id, &forged).await;
    assert!(response.starts_with(b"HTTP/1.1 401"));
    socket.send(Message::Text(serde_json::json!({"id":1,"method":"pane_input","params":{"pane_id":f.f.pane,"run_id":f.f.run,"data_base64":"cHJpdmF0ZV9pbnB1dAo"}}).to_string().into())).await.unwrap();
    let reply = socket.next().await.unwrap().unwrap().into_text().unwrap();
    let reply: serde_json::Value = serde_json::from_str(&reply).unwrap();
    assert_eq!(reply["id"], 1);
    assert!(reply.get("error").is_none(), "{reply}");
    let close_id = id();
    connection
        .handle
        .send_link(&Control::RealmClose {
            request_id: close_id,
            realm_id: realm.realm_id,
        })
        .unwrap();
    let event = connection.event().await;
    assert!(
        matches!(event.control, Control::RealmClosed { request_id, realm_id } if request_id == close_id && realm_id == realm.realm_id)
    );
    event.completion.finish(Ok(()));
    let closed = tokio::time::timeout(std::time::Duration::from_secs(5), socket.next())
        .await
        .unwrap();
    assert!(closed.is_none() || matches!(closed, Some(Err(_)) | Some(Ok(Message::Close(_)))));
    drop(socket);
    let shared = f.shared();
    let returned = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        shared.transport_slots.acquire_many(before as u32),
    )
    .await
    .unwrap()
    .unwrap();
    drop(returned);
    let status =
        f.f.client
            .get(format!(
                "{}/api/v1/panes/{}/status",
                f.f.server.url(),
                f.f.pane
            ))
            .header("cookie", &f.f.cookie)
            .send()
            .await
            .unwrap()
            .json::<serde_json::Value>()
            .await
            .unwrap();
    assert_eq!(status["run_id"], f.f.run.to_string());
    connection.finish().await;
    f.finish().await;
}

#[tokio::test]
async fn virtual_http_shares_actual_normal_transport_budget_and_busy_reject_keeps_other_channels_alive()
 {
    let f = Fixture::new().await;
    let mut connection = f.connection().await;
    let realm = connection.realm(Role::TerminalClient).await;
    let shared = f.shared();
    let available = shared.transport_slots.available_permits();
    let held = shared
        .transport_slots
        .clone()
        .acquire_many_owned(available as u32)
        .await
        .unwrap();
    let channel = id();
    let request = id();
    let stream = connection.handle.reserve(channel).unwrap();
    connection
        .handle
        .send(
            channel,
            &Control::Open {
                request_id: request,
                realm_id: realm.realm_id,
                kind: ChannelKind::Http,
            },
        )
        .unwrap();
    let event = connection.event().await;
    assert!(
        matches!(event.control, Control::Error { request_id, code:ErrorCode::Busy } if request_id == request)
    );
    connection.handle.rejected(channel).unwrap();
    event.completion.finish(Ok(()));
    drop(stream);
    drop(held);
    let response = connection
        .http(
            realm.realm_id,
            "GET /api/v1/state HTTP/1.1\r\nHost: machine.invalid\r\n\r\n",
        )
        .await;
    assert!(response.starts_with(b"HTTP/1.1 200"));
    connection.finish().await;
    f.finish().await;
}

#[tokio::test]
async fn summary_is_metadata_only_and_changes_only_on_actual_source_publication() {
    use std::task::Poll;
    let f = Fixture::new().await;
    let mut connection = f.connection().await;
    let realm = connection.realm(Role::Summary).await;
    let mut stream = connection.open(realm.realm_id, ChannelKind::Summary).await;
    let len = stream.read_u32().await.unwrap() as usize;
    assert!(len <= 32768);
    let mut bytes = vec![0; len];
    stream.read_exact(&mut bytes).await.unwrap();
    let value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(value.as_object().unwrap().len(), 3);
    let row = &value["workspaces"][0];
    assert_eq!(row["workspace_id"], f.f.workspace.to_string());
    assert_eq!(row.as_object().unwrap().len(), 5);
    assert_eq!(row["tab_count"], 1);
    assert_eq!(row["pane_count"], 1);
    let mut one = [0];
    let mut read = tokio::io::ReadBuf::new(&mut one);
    std::future::poll_fn(|cx| {
        assert!(
            tokio::io::AsyncRead::poll_read(std::pin::Pin::new(&mut stream), cx, &mut read)
                .is_pending()
        );
        Poll::Ready(())
    })
    .await;
    let response = f.f.client.post(format!("{}/api/v1/workspace-operations", f.f.server.url()))
        .header("cookie", &f.f.cookie)
        .json(&serde_json::json!({"op":"add_tab","workspace_id":f.f.workspace,"cwd":f.f.root.to_str().unwrap(),"shell":"/bin/cat"})).send().await.unwrap();
    assert_eq!(response.status(), 200);
    let len = stream.read_u32().await.unwrap() as usize;
    let mut bytes = vec![0; len];
    stream.read_exact(&mut bytes).await.unwrap();
    let value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(value["workspaces"][0]["tab_count"], 2);
    assert_eq!(value["workspaces"][0]["pane_count"], 2);
    drop(stream);
    connection.finish().await;
    f.finish().await;
}
