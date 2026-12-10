//! Actual private root/kernel peer, current Auth/Hub, and Unix mux fixtures.
use super::*;
use crate::runtime::{Shared, http::AgentHttpFixture};
use sodashitsu_machines::{
    control::{ChannelKind, Control, ErrorCode, Role},
    wire::{Decoder, Encoder},
};
use std::sync::Arc;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::UnixStream,
};
use uuid::Uuid;

mod cdp;
mod clipboard;
mod conversation;
mod desktop;
mod desktop_controller;
mod dropped_file;
mod git_mux;
mod git_owner;
mod graph_links;
mod history;
mod inline_png;
mod operator_exec;
mod operator_memory;
mod operator_skill;
mod pane_questions;
mod preview;
mod terminal_file_download;
mod transfer_ownership;
fn id() -> Uuid {
    sodashitsu_domain::new_id().unwrap()
}

fn json_post(path: &str, payload: &str) -> String {
    format!(
        "POST {path} HTTP/1.1\r\nHost: machine.invalid\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{payload}",
        payload.len()
    )
}

fn successful_http_body(reply: &[u8]) -> &[u8] {
    assert!(reply.starts_with(b"HTTP/1.1 200"));
    let end = reply
        .windows(4)
        .position(|bytes| bytes == b"\r\n\r\n")
        .unwrap()
        + 4;
    &reply[end..]
}
pub(super) struct Fixture {
    pub(super) f: AgentHttpFixture,
    pub(super) realms: realm::Realms,
    instance: Uuid,
}
pub(super) struct Peer {
    pub(super) proof: peer::VerifiedUnixPeer,
    pub(super) lifetime: peer::Lifetime,
    _a: UnixStream,
    _b: UnixStream,
}
impl Fixture {
    pub(super) async fn new() -> Self {
        Self::from_http(AgentHttpFixture::new().await).await
    }

    async fn from_http(f: AgentHttpFixture) -> Self {
        let located = endpoint::Located::read(f.config.state_dir.clone())
            .await
            .unwrap();
        let instance = located.record.instance();
        let realms = f
            .server
            .shared
            .bridge_realms
            .get()
            .unwrap()
            .upgrade()
            .unwrap();
        Self {
            f,
            realms,
            instance,
        }
    }
    pub(super) fn shared(&self) -> Arc<Shared> {
        self.f.server.shared.clone()
    }
    pub(super) async fn peer(&self) -> Peer {
        let located = endpoint::Located::read(self.f.config.state_dir.clone())
            .await
            .unwrap();
        let (a, b) = UnixStream::pair().unwrap();
        // Unit realm tests retain a real kernel socket and the actual checked
        // server root/instance. Full service tests below use its live listener.
        let (proof, lifetime) =
            peer::authenticate(&b, &located.root, self.instance, self.instance).unwrap();
        Peer {
            proof,
            lifetime,
            _a: a,
            _b: b,
        }
    }
    pub(super) async fn finish(self) {
        self.realms.prune_for_test();
        drop(self.realms);
        self.f.finish().await;
    }
    async fn connection(&self) -> Connection {
        let located = endpoint::Located::read(self.f.config.state_dir.clone())
            .await
            .unwrap();
        let mut a = located.connect().await.unwrap();
        let nonce = id();
        let mut ae = Encoder::new();
        let mut ad = Decoder::new();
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
        let Control::Hello {
            server_instance_id,
            capabilities,
            ..
        } = io::read(&mut a, &mut ad)
            .await
            .unwrap()
            .unwrap()
            .control()
            .unwrap()
        else {
            panic!("expected the bridge Hello");
        };
        assert_eq!(server_instance_id, self.instance);
        let (handle, owner, events) = mux::start(Box::new(a), nonce, ad, ae).unwrap();
        Connection {
            handle,
            owner,
            events,
            capabilities,
        }
    }
}
#[tokio::test]
async fn verified_bridge_session_cannot_submit_a_local_agent_report_read() {
    let f = Fixture::new().await;
    let peer = f.peer().await;
    let link = id();
    let realm = f
        .realms
        .open(&peer.proof, link, Role::TerminalClient)
        .unwrap();
    let secret = f
        .realms
        .actor(link, realm.realm_id)
        .unwrap()
        .secret()
        .unwrap();
    let shared = f.shared();
    let caller = shared.agents.caller(secret).unwrap();
    let target = shared.agents.bind(caller, f.f.target()).unwrap();
    use crate::runtime::panes::ReportKind;
    for kind in [ReportKind::Parent, ReportKind::Subagents] {
        assert!(matches!(
            shared.panes.read_agent_report(target.clone(), kind).await,
            Err(crate::runtime::agents::Failure::Unauthorized)
        ));
    }
    assert!(matches!(
        shared.panes.binding_scope(target).await,
        Err(crate::runtime::agents::Failure::Unauthorized)
    ));
    f.realms.close(link, realm.realm_id).unwrap();
    drop(peer);
    f.finish().await;
}

#[tokio::test]
async fn verified_bridge_session_cannot_submit_a_local_work_binding() {
    use sodashitsu_protocol::work_binding::{Action, Request, Scope};

    let f = Fixture::new().await;
    let peer = f.peer().await;
    let link = id();
    let realm = f
        .realms
        .open(&peer.proof, link, Role::TerminalClient)
        .unwrap();
    let secret = f
        .realms
        .actor(link, realm.realm_id)
        .unwrap()
        .secret()
        .unwrap();
    let shared = f.shared();
    let caller = shared.agents.caller(secret).unwrap();
    let target = f.f.target();
    let request = Request {
        scope: Scope {
            workspace_id: target.workspace_id(),
            pane_id: target.pane_id(),
            run_id: target.run_id(),
        },
        action: Action::Read,
    };
    assert!(matches!(
        shared.work_binding.execute(caller.clone(), request).await,
        Err(crate::runtime::Error::Unauthorized)
    ));
    assert!(matches!(
        shared
            .work_binding
            .execute_memory(
                caller,
                request.scope,
                id(),
                sodashitsu_protocol::work_memory::Action::List,
            )
            .await,
        Err(crate::runtime::Error::Unauthorized)
    ));
    f.realms.close(link, realm.realm_id).unwrap();
    drop(peer);
    f.finish().await;
}

#[tokio::test]
async fn verified_bridge_session_cannot_submit_local_git_queries() {
    use crate::runtime::{files, git_history};

    let f = Fixture::new().await;
    let peer = f.peer().await;
    let link = id();
    let realm = f
        .realms
        .open(&peer.proof, link, Role::TerminalClient)
        .unwrap();
    let secret = f
        .realms
        .actor(link, realm.realm_id)
        .unwrap()
        .secret()
        .unwrap();
    let shared = f.shared();
    let caller = shared.workspace_files.caller(secret).unwrap();
    let body = serde_json::to_vec(&serde_json::json!({"workspace_id": f.f.workspace})).unwrap();
    let request = sodashitsu_workspace_files::ScopeRequest::parse(&body).unwrap();
    assert_eq!(
        shared
            .git_history
            .execute(caller.clone(), request.clone(), git_history::deadline())
            .await,
        Err(git_history::Failure::Scope(files::Failure::Unauthorized))
    );
    assert_eq!(
        shared
            .git_history
            .changes(caller.clone(), request, git_history::deadline())
            .await,
        Err(git_history::Failure::Scope(files::Failure::Unauthorized))
    );
    let diff = serde_json::to_vec(&serde_json::json!({
        "workspace_id":f.f.workspace,
        "commit_id":"a".repeat(40),
        "path":null,
    }))
    .unwrap();
    let request = sodashitsu_workspace_files::GitCommitDiffRequest::parse(&diff).unwrap();
    assert_eq!(
        shared
            .git_history
            .commit_diff(caller.clone(), request, git_history::deadline())
            .await,
        Err(git_history::Failure::Scope(files::Failure::Unauthorized))
    );
    let worktree = serde_json::to_vec(&serde_json::json!({
        "workspace_id":f.f.workspace,
        "mode":"staged",
        "path":null,
    }))
    .unwrap();
    let request = sodashitsu_workspace_files::GitWorktreeDiffRequest::parse(&worktree).unwrap();
    assert_eq!(
        shared
            .git_history
            .worktree_diff(caller, request, git_history::deadline())
            .await,
        Err(git_history::Failure::Scope(files::Failure::Unauthorized))
    );
    f.realms.close(link, realm.realm_id).unwrap();
    drop(peer);
    f.finish().await;
}

struct Connection {
    capabilities: Vec<String>,
    handle: mux::Handle,
    owner: mux::Owner,
    events: tokio::sync::mpsc::Receiver<mux::Incoming>,
}
impl Connection {
    async fn open_websocket(
        &mut self,
        realm: Uuid,
    ) -> (
        tokio_tungstenite::WebSocketStream<super::stream::MuxStream>,
        Uuid,
    ) {
        self.open_websocket_with_origin(realm, None).await
    }

    async fn open_websocket_with_origin(
        &mut self,
        realm: Uuid,
        origin: Option<&str>,
    ) -> (
        tokio_tungstenite::WebSocketStream<super::stream::MuxStream>,
        Uuid,
    ) {
        use futures_util::StreamExt;
        use serde_json::Value;
        use tokio_tungstenite::tungstenite::client::IntoClientRequest;
        let stream = self.open(realm, ChannelKind::Ws).await;
        let mut request = "ws://machine.invalid/api/v1/ws"
            .into_client_request()
            .unwrap();
        request
            .headers_mut()
            .insert("sec-websocket-protocol", "soda.v1".parse().unwrap());
        if let Some(origin) = origin {
            request.headers_mut().insert(
                crate::runtime::http::preview_origin::RELAY_HEADER,
                origin.parse().unwrap(),
            );
        }
        let (mut socket, upgrade) = tokio_tungstenite::client_async(request, stream)
            .await
            .unwrap();
        assert_eq!(upgrade.status(), 101);
        let frame = tokio::time::timeout(std::time::Duration::from_secs(3), socket.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        let welcome: Value = serde_json::from_str(frame.to_text().unwrap()).unwrap();
        assert_eq!(welcome["event"], "welcome");
        let id = welcome["connection_id"].as_str().unwrap().parse().unwrap();
        (socket, id)
    }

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
        self.try_open(realm, kind).await.unwrap().1
    }
    async fn try_open(
        &mut self,
        realm: Uuid,
        kind: ChannelKind,
    ) -> std::result::Result<(Uuid, super::stream::MuxStream), ErrorCode> {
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
        match event.control {
            Control::Opened { request_id } if request_id == request => {
                self.handle.opened(channel).unwrap();
                event.completion.finish(Ok(()));
                Ok((channel, stream))
            }
            Control::Error { request_id, code } if request_id == request => {
                self.handle.rejected(channel).unwrap();
                event.completion.finish(Ok(()));
                drop(stream);
                Err(code)
            }
            _ => panic!("uncorrelated Open reply"),
        }
    }
    async fn http(&mut self, realm: Uuid, request: &str) -> Vec<u8> {
        self.channel_http(realm, ChannelKind::Http, request).await
    }
    async fn operator_http(&mut self, realm: Uuid, request: &str) -> Vec<u8> {
        self.channel_http(realm, ChannelKind::OperatorRequests, request)
            .await
    }
    async fn launch_operator(
        &mut self,
        realm: Uuid,
        workspace_id: sodashitsu_tasks::Id,
        request_id: sodashitsu_tasks::Id,
    ) -> (
        sodashitsu_tasks::machine_operator::Claim,
        sodashitsu_tasks::operator::Location,
    ) {
        use sodashitsu_tasks::{
            Id, machine_operator as operator,
            operator::{Activation, Location},
        };
        let identifier = || Id::parse(&id().to_string()).unwrap();
        let claim = operator::Request::Claim {
            workspace_id,
            request_id,
        };
        let response = self
            .operator_http(realm, &json_post(operator::PATH, &claim.encode().unwrap()))
            .await;
        let operator::Reply::Claimed { claim, .. } =
            claim.parse_reply(successful_http_body(&response)).unwrap()
        else {
            panic!("expected a current operator claim");
        };
        let location = Location {
            workspace: identifier(),
            tab: identifier(),
            pane: identifier(),
            run: identifier(),
        };
        let finish = operator::Request::Finish {
            workspace_id,
            request_id,
            claim: operator::Claim::new(*claim.bytes()).unwrap(),
            result: Activation::Launched(location),
        };
        let response = self
            .operator_http(realm, &json_post(operator::PATH, &finish.encode().unwrap()))
            .await;
        assert!(matches!(
            finish.parse_reply(successful_http_body(&response)),
            Ok(operator::Reply::Finished { .. })
        ));
        (claim, location)
    }
    async fn channel_http(&mut self, realm: Uuid, kind: ChannelKind, request: &str) -> Vec<u8> {
        let mut stream = self.open(realm, kind).await;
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
        ("POST", "/api/v1/work/memory"),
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

#[tokio::test]
async fn operator_actor_is_revoked_before_detach_and_never_transferred_by_resume() {
    let f = Fixture::new().await;
    let first = f.peer().await;
    let next = f.peer().await;
    let old_link = id();
    let new_link = id();
    let realm = f
        .realms
        .open(&first.proof, old_link, Role::TerminalClient)
        .unwrap();
    let old = f.realms.actor(old_link, realm.realm_id).unwrap();
    let old_grant = old.downgrade();
    assert!(old.current() && old_grant.current() && old_grant.belongs_to(&old));
    first.lifetime.close();
    assert!(!old.current() && !old_grant.current());
    f.realms.detach(old_link);
    f.realms
        .resume(&next.proof, new_link, realm.realm_id, &realm.token)
        .unwrap();
    let current = f.realms.actor(new_link, realm.realm_id).unwrap();
    assert!(current.current() && !old_grant.belongs_to(&current) && !old_grant.current());
    f.realms.close(new_link, realm.realm_id).unwrap();
    f.finish().await;
}

#[tokio::test]
async fn operator_request_channels_are_separate_in_the_live_bridge() {
    use sodashitsu_tasks::machine_operator::{PATH, REQUEST_BYTES, Reply, Request};

    let f = Fixture::from_http(AgentHttpFixture::with_project().await).await;
    let mut connection = f.connection().await;
    assert!(connection.capabilities.iter().any(|capability| {
        capability == sodashitsu_machines::control::OPERATOR_REQUESTS_CAPABILITY
    }));
    let realm = connection.realm(Role::TerminalClient).await;
    let summary = connection.realm(Role::Summary).await;
    assert!(matches!(
        connection
            .try_open(summary.realm_id, ChannelKind::OperatorRequests)
            .await,
        Err(ErrorCode::Unauthorized)
    ));
    let quoted_post = |path: &str, body: &str| {
        format!(
            "POST {path} HTTP/1.1\r\nHost: machine.invalid\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        )
    };
    let request = Request::List {
        workspace_id: sodashitsu_tasks::Id::parse(&f.f.workspace.to_string()).unwrap(),
        after_request_id: None,
    };
    let body = request.encode().unwrap();
    let post = quoted_post(PATH, &body);
    let public =
        f.f.client
            .post(format!("{}{PATH}", f.f.server.url()))
            .header("cookie", &f.f.cookie)
            .header("content-type", "application/json")
            .body(body.clone())
            .send()
            .await
            .unwrap();
    assert_eq!(public.status(), 404);
    let ordinary_private_path = connection.http(realm.realm_id, &post).await;
    assert!(ordinary_private_path.starts_with(b"HTTP/1.1 404"));
    let private_reply = connection.operator_http(realm.realm_id, &post).await;
    let (headers, body) = private_reply.split_at(
        private_reply
            .windows(4)
            .position(|bytes| bytes == b"\r\n\r\n")
            .unwrap()
            + 4,
    );
    assert!(headers.starts_with(b"HTTP/1.1 200"));
    assert!(
        std::str::from_utf8(headers)
            .unwrap()
            .contains("cache-control: no-store")
    );
    assert!(
        matches!(request.parse_reply(body), Ok(Reply::Listed { requests, .. }) if requests.is_empty())
    );
    let overflow = quoted_post(PATH, &" ".repeat(REQUEST_BYTES + 1));
    assert!(
        connection
            .operator_http(realm.realm_id, &overflow)
            .await
            .starts_with(b"HTTP/1.1 413")
    );
    let malformed = quoted_post(PATH, r#"{"action":"list","action":"claim"}"#);
    assert!(
        connection
            .operator_http(realm.realm_id, &malformed)
            .await
            .starts_with(b"HTTP/1.1 400")
    );
    let public_path = "GET /api/v1/state HTTP/1.1\r\nHost: machine.invalid\r\n\r\n";
    assert!(
        connection
            .operator_http(realm.realm_id, public_path)
            .await
            .starts_with(b"HTTP/1.1 404")
    );
    let ordinary = connection.http(realm.realm_id, public_path).await;
    assert!(ordinary.starts_with(b"HTTP/1.1 200"));
    connection.finish().await;
    f.finish().await;
}

#[tokio::test]
async fn idle_summary_close_joins_its_job_and_allows_a_new_summary_on_the_same_live_link() {
    let f = Fixture::new().await;
    let mut connection = f.connection().await;
    let realm = connection.realm(Role::Summary).await;
    let (channel, mut stream) = connection
        .try_open(realm.realm_id, ChannelKind::Summary)
        .await
        .unwrap();
    let len = stream.read_u32().await.unwrap() as usize;
    let mut initial = vec![0; len];
    stream.read_exact(&mut initial).await.unwrap();
    connection
        .handle
        .abort_channel(channel, sodashitsu_machines::control::Reason::Cancelled)
        .unwrap();
    drop(stream);
    // A Busy response is a known refusal while the old real task is joining;
    // each attempt is a fresh read-only subscription, not a replayed operation.
    let mut next = tokio::time::timeout(std::time::Duration::from_secs(2), async {
        loop {
            match connection
                .try_open(realm.realm_id, ChannelKind::Summary)
                .await
            {
                Ok((_, stream)) => break stream,
                Err(ErrorCode::Busy) => tokio::task::yield_now().await,
                Err(_) => panic!("summary close must not fault its physical link"),
            }
        }
    })
    .await
    .unwrap();
    let len = next.read_u32().await.unwrap() as usize;
    let mut bytes = vec![0; len];
    next.read_exact(&mut bytes).await.unwrap();
    assert_eq!(bytes, initial);
    assert!(!connection.handle.is_closed());
    let terminal = connection.realm(Role::TerminalClient).await;
    assert!(
        connection
            .http(
                terminal.realm_id,
                "GET /api/v1/state HTTP/1.1\r\nHost: machine.invalid\r\n\r\n"
            )
            .await
            .starts_with(b"HTTP/1.1 200")
    );
    drop(next);
    connection.finish().await;
    f.finish().await;
}
#[tokio::test]
async fn summary_peer_half_close_keeps_metadata_direction_live_until_actual_channel_close() {
    let f = Fixture::new().await;
    let mut connection = f.connection().await;
    let realm = connection.realm(Role::Summary).await;
    let mut stream = connection.open(realm.realm_id, ChannelKind::Summary).await;
    let len = stream.read_u32().await.unwrap() as usize;
    let mut bytes = vec![0; len];
    stream.read_exact(&mut bytes).await.unwrap();
    stream.shutdown().await.unwrap();
    let response=f.f.client.post(format!("{}/api/v1/workspace-operations",f.f.server.url())).header("cookie",&f.f.cookie).json(&serde_json::json!({"op":"add_tab","workspace_id":f.f.workspace,"cwd":f.f.root.to_str().unwrap(),"shell":"/bin/cat"})).send().await.unwrap();
    assert_eq!(response.status(), 200);
    let len = stream.read_u32().await.unwrap() as usize;
    let mut bytes = vec![0; len];
    stream.read_exact(&mut bytes).await.unwrap();
    let value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(value["workspaces"][0]["tab_count"], 2);
    drop(stream);
    connection.finish().await;
    f.finish().await;
}

#[tokio::test]
async fn detected_root_mode_identity_and_lock_damage_revoke_existing_ws_grants_not_only_new_link() {
    use crate::runtime::lifecycle::Status;
    use futures_util::StreamExt;
    use std::{
        os::unix::fs::{DirBuilderExt, PermissionsExt},
        time::Duration,
    };
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;
    for damage in 0..3 {
        let f = Fixture::new().await;
        let mut connection = f.connection().await;
        let realm = connection.realm(Role::TerminalClient).await;
        let secret = f.realms.secret_for_test(realm.realm_id);
        let stream = connection.open(realm.realm_id, ChannelKind::Ws).await;
        let mut request = "ws://machine.invalid/api/v1/ws"
            .into_client_request()
            .unwrap();
        request
            .headers_mut()
            .insert("sec-websocket-protocol", "soda.v1".parse().unwrap());
        let (mut socket, _) = tokio_tungstenite::client_async(request, stream)
            .await
            .unwrap();
        let welcome: serde_json::Value =
            serde_json::from_str(&socket.next().await.unwrap().unwrap().into_text().unwrap())
                .unwrap();
        let ws = Uuid::parse_str(welcome["connection_id"].as_str().unwrap()).unwrap();
        let shared = f.shared();
        assert!(
            shared
                .clients
                .connection(&shared.auth, secret.clone(), ws)
                .is_ok()
        );
        let located = endpoint::Located::read(f.f.config.state_dir.clone())
            .await
            .unwrap();
        let address = located.record.socket_address().unwrap();
        let state = f.f.config.state_dir.clone();
        let moved = f.f.root.join("moved-state");
        let mut status = shared.clients.subscribe();
        match damage {
            0 => std::fs::set_permissions(&state, std::fs::Permissions::from_mode(0o755)).unwrap(),
            1 => std::fs::set_permissions(
                state.join("server.lock"),
                std::fs::Permissions::from_mode(0o644),
            )
            .unwrap(),
            _ => {
                std::fs::rename(&state, &moved).unwrap();
                std::fs::DirBuilder::new()
                    .mode(0o700)
                    .create(&state)
                    .unwrap();
            }
        }
        // Use the already-known actual abstract address. A normal CLI correctly
        // refuses an unsafe root before connecting, so it cannot drive B's check.
        let probe = tokio::net::UnixStream::connect_addr(&address).await;
        let seen = tokio::time::timeout(Duration::from_secs(1), async {
            loop {
                if *status.borrow_and_update() == Status::Fault {
                    break;
                }
                status.changed().await.unwrap();
            }
        })
        .await
        .is_ok();
        match damage {
            0 => std::fs::set_permissions(&state, std::fs::Permissions::from_mode(0o700)).unwrap(),
            1 => std::fs::set_permissions(
                state.join("server.lock"),
                std::fs::Permissions::from_mode(0o600),
            )
            .unwrap(),
            _ => {
                std::fs::remove_dir(&state).unwrap();
                std::fs::rename(&moved, &state).unwrap();
            }
        }
        let revoked = shared.clients.connection(&shared.auth, secret, ws).is_err();
        drop(probe);
        drop(socket);
        connection.handle.stop();
        assert!(connection.owner.wait().await.physical_joined);
        drop(connection);
        drop(located);
        drop(f.realms);
        drop(shared);
        let result = f.f.server.shutdown().await;
        std::fs::remove_dir_all(f.f.root).unwrap();
        assert!(
            seen && revoked,
            "namespace damage {damage} did not seal actual current authority"
        );
        assert!(
            result.is_err(),
            "corrupted namespace must not report successful normal shutdown"
        );
    }
}

#[tokio::test]
async fn operator_project_edit_routes_have_dedicated_roles_and_body_limits() {
    use sodashitsu_tasks::machine_operator::{REQUEST_BYTES, project_edit::Kind};

    let f = Fixture::from_http(AgentHttpFixture::with_project().await).await;
    let mut connection = f.connection().await;
    let realm = connection.realm(Role::TerminalClient).await;
    let summary = connection.realm(Role::Summary).await;
    assert!(matches!(
        connection
            .try_open(summary.realm_id, ChannelKind::OperatorRequests)
            .await,
        Err(ErrorCode::Unauthorized)
    ));
    let post = |kind: Kind, body: &str| {
        format!(
            "POST {} HTTP/1.1\r\nHost: machine.invalid\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            kind.path(),
            body.len()
        )
    };
    for kind in [Kind::Read, Kind::Save, Kind::Status] {
        let raw = post(kind, "{}");
        assert!(
            connection
                .http(realm.realm_id, &raw)
                .await
                .starts_with(b"HTTP/1.1 404")
        );
        let reply = connection.operator_http(realm.realm_id, &raw).await;
        assert!(reply.starts_with(b"HTTP/1.1 400"));
        assert!(
            std::str::from_utf8(&reply)
                .unwrap()
                .contains("cache-control: no-store")
        );
        let public =
            f.f.client
                .post(format!("{}{}", f.f.server.url(), kind.path()))
                .header("cookie", &f.f.cookie)
                .header("content-type", "application/json")
                .body("{}")
                .send()
                .await
                .unwrap();
        assert_eq!(public.status(), 404);
    }

    let oversized_small_route = " ".repeat(REQUEST_BYTES + 1);
    for kind in [Kind::Read, Kind::Status] {
        assert!(
            connection
                .operator_http(realm.realm_id, &post(kind, &oversized_small_route))
                .await
                .starts_with(b"HTTP/1.1 413")
        );
    }
    let edit = post(Kind::Save, &oversized_small_route);
    assert!(
        connection
            .operator_http(realm.realm_id, &edit)
            .await
            .starts_with(b"HTTP/1.1 400")
    );

    let large_body_slots =
        f.f.server
            .shared
            .operator_write_bodies
            .clone()
            .try_acquire_many_owned(2)
            .unwrap();
    assert!(
        connection
            .operator_http(realm.realm_id, &edit)
            .await
            .starts_with(b"HTTP/1.1 429")
    );
    assert!(
        connection
            .operator_http(realm.realm_id, &post(Kind::Status, "{}"))
            .await
            .starts_with(b"HTTP/1.1 400")
    );
    drop(large_body_slots);
    assert!(
        connection
            .operator_http(realm.realm_id, &edit)
            .await
            .starts_with(b"HTTP/1.1 400")
    );
    let mut slow_body = connection
        .open(realm.realm_id, ChannelKind::OperatorRequests)
        .await;
    let partial = format!(
        "POST {} HTTP/1.1\r\nHost: machine.invalid\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: 4096\r\n\r\n{{",
        Kind::Save.path(),
    );
    slow_body.write_all(partial.as_bytes()).await.unwrap();
    let mut response = Vec::new();
    tokio::time::timeout(
        std::time::Duration::from_secs(4),
        slow_body.read_to_end(&mut response),
    )
    .await
    .expect("slow edit body should expire before the channel's ordinary deadline")
    .unwrap();
    assert!(response.starts_with(b"HTTP/1.1 408"));
    assert_eq!(
        f.f.server.shared.operator_write_bodies.available_permits(),
        2
    );
    drop(slow_body);
    connection.finish().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn operator_project_edit_finishes_after_the_accepted_channel_is_closed() {
    use sodashitsu_tasks::{
        Id, machine_operator as operator, machine_operator::project_edit as edit,
    };
    use sodashitsu_workspace_files::{self as files, FilePath, Text, Version};

    let (fixture, requests) = AgentHttpFixture::with_operator_requests().await;
    let f = Fixture::from_http(fixture).await;
    let mut connection = f.connection().await;
    let realm = connection.realm(Role::TerminalClient).await.realm_id;
    let workspace_id = Id::parse(&f.f.workspace.to_string()).unwrap();
    let request_id = Id::parse(requests[0]["request_id"].as_str().unwrap()).unwrap();
    let identifier = || Id::parse(&id().to_string()).unwrap();
    let (claim, location) = connection
        .launch_operator(realm, workspace_id, request_id)
        .await;

    let scope = edit::Scope {
        workspace_id,
        request_id,
        run_id: location.run,
    };
    let request = |operation| edit::Request {
        scope,
        claim: operator::Claim::new(*claim.bytes()).unwrap(),
        operation,
    };
    let send = |request: &edit::Request| {
        json_post(request.operation.kind().path(), &request.encode().unwrap())
    };
    let project = f.f.root.join("project");
    let managed = FilePath::parse(".soda/agent-memory/note.md").unwrap();
    let managed_path = project.join(managed.as_str());
    std::fs::create_dir_all(managed_path.parent().unwrap()).unwrap();
    std::fs::write(&managed_path, "managed").unwrap();
    let read_managed = request(edit::Operation::Read {
        read_id: identifier(),
        path: managed.clone(),
    });
    let observed = connection.operator_http(realm, &send(&read_managed)).await;
    assert!(matches!(
        edit::Reply::parse_for(&read_managed, successful_http_body(&observed)).unwrap(),
        edit::Reply::Read { document_id: None, text, .. } if text.as_str() == "managed"
    ));
    let forged = request(edit::Operation::Save {
        document_id: files::Id::parse(&id().to_string()).unwrap(),
        path: managed,
        version: Version::of(b"managed"),
        text: Text::parse("changed").unwrap(),
    });
    assert!(
        connection
            .operator_http(realm, &send(&forged))
            .await
            .starts_with(b"HTTP/1.1 400")
    );
    assert_eq!(std::fs::read(managed_path).unwrap(), b"managed");

    let path = FilePath::parse("note.txt").unwrap();
    let target = project.join(path.as_str());
    std::fs::write(&target, "before").unwrap();
    let read = request(edit::Operation::Read {
        read_id: identifier(),
        path: path.clone(),
    });
    let observed = connection.operator_http(realm, &send(&read)).await;
    let edit::Reply::Read {
        document_id: Some(document_id),
        version,
        ..
    } = edit::Reply::parse_for(&read, successful_http_body(&observed)).unwrap()
    else {
        panic!("expected an editable document")
    };
    let save = request(edit::Operation::Save {
        document_id,
        path: path.clone(),
        version,
        text: Text::parse("after").unwrap(),
    });
    let status = request(edit::Operation::Status { document_id, path });
    let shared = f.shared();
    let (inside, release) = shared
        .extensions
        .tasks()
        .unwrap()
        .pause_next_edit_permission(files::State::Writing);
    let mut stream = connection.open(realm, ChannelKind::OperatorRequests).await;
    stream.write_all(send(&save).as_bytes()).await.unwrap();
    stream.shutdown().await.unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(2), inside)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(shared.files.workspace_write.available_permits(), 0);
    let retired = stream.retired();
    stream.abort_unsent();
    drop(stream);
    assert!(
        tokio::time::timeout(std::time::Duration::from_secs(2), retired)
            .await
            .unwrap()
    );
    assert_eq!(std::fs::read(&target).unwrap(), b"before");
    let still_running = connection.operator_http(realm, &send(&status)).await;
    assert!(matches!(
        edit::Reply::parse_for(&status, successful_http_body(&still_running)).unwrap(),
        edit::Reply::Status { status, .. } if *status.state() == files::State::Writing
    ));
    release.send(()).unwrap();
    let settled = tokio::time::timeout(std::time::Duration::from_secs(2), async {
        loop {
            let response = connection.operator_http(realm, &send(&status)).await;
            let edit::Reply::Status { status, .. } =
                edit::Reply::parse_for(&status, successful_http_body(&response)).unwrap()
            else {
                panic!("expected a receipt")
            };
            if status.state().terminal() {
                break status;
            }
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(*settled.state(), files::State::Saved);
    assert_eq!(*settled.effect(), files::Effect::Replaced);
    assert_eq!(std::fs::read(target).unwrap(), b"after");
    assert_eq!(shared.files.workspace_write.available_permits(), 1);
    assert!(!std::fs::read_dir(project).unwrap().any(|entry| {
        entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with(".soda-tmp-")
    }));
    connection.finish().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn operator_project_git_checks_terminal_scope_through_publication() {
    use crate::runtime::git_history::tests::fixture_git;
    use sodashitsu_tasks::{
        Id,
        machine_operator::{REQUEST_BYTES, project_git_status as wire},
    };
    use std::{fs, time::Duration};

    let (fixture, requests) = AgentHttpFixture::with_operator_requests().await;
    let f = Fixture::from_http(fixture).await;
    let root = &f.f.root;
    let project = root.join("project");
    fixture_git(root, &["init", "-b", "main"]);
    fs::write(project.join("note"), b"before").unwrap();
    fs::write(root.join("outside"), b"before").unwrap();
    fixture_git(
        root,
        &["add", "--", "project/note", "project/task.md", "outside"],
    );
    fixture_git(root, &["commit", "-m", "initial"]);
    let initial = fixture_git(root, &["rev-parse", "HEAD"]);
    fs::write(root.join("outside"), b"outside commit").unwrap();
    fixture_git(root, &["add", "--", "outside"]);
    fixture_git(root, &["commit", "-m", "only outside"]);

    fs::write(project.join("note"), b"after").unwrap();
    fs::write(root.join("outside"), b"private neighboring change").unwrap();
    fs::write(project.join("added"), b"untracked").unwrap();

    let mut connection = f.connection().await;
    let realm = connection.realm(Role::TerminalClient).await.realm_id;
    let foreign = connection.realm(Role::TerminalClient).await.realm_id;
    let workspace_id = Id::parse(&f.f.workspace.to_string()).unwrap();
    let request_id = Id::parse(requests[0]["request_id"].as_str().unwrap()).unwrap();
    let (claim, location) = connection
        .launch_operator(realm, workspace_id, request_id)
        .await;
    let request = wire::Request {
        query: wire::Query {
            workspace_id,
            request_id,
            run_id: location.run,
            read_id: Id::parse(&id().to_string()).unwrap(),
        },
        claim,
    };
    let body = request.encode().unwrap();
    let http = json_post(wire::PATH, &body);
    assert!(
        connection
            .http(realm, &http)
            .await
            .starts_with(b"HTTP/1.1 404")
    );
    assert_eq!(
        f.f.client
            .post(format!("{}{}", f.f.server.url(), wire::PATH))
            .header("cookie", &f.f.cookie)
            .header("content-type", "application/json")
            .body(body)
            .send()
            .await
            .unwrap()
            .status(),
        404
    );
    assert!(
        connection
            .operator_http(foreign, &http)
            .await
            .starts_with(b"HTTP/1.1 404")
    );
    let oversized = json_post(wire::PATH, &" ".repeat(REQUEST_BYTES + 1));
    assert!(
        connection
            .operator_http(realm, &oversized)
            .await
            .starts_with(b"HTTP/1.1 413")
    );
    let mut slow = connection.open(realm, ChannelKind::OperatorRequests).await;
    let partial = format!(
        "POST {} HTTP/1.1\r\nHost: machine.invalid\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {REQUEST_BYTES}\r\n\r\n{{",
        wire::PATH,
    );
    slow.write_all(partial.as_bytes()).await.unwrap();
    let mut timeout = Vec::new();
    tokio::time::timeout(Duration::from_secs(4), slow.read_to_end(&mut timeout))
        .await
        .unwrap()
        .unwrap();
    assert!(timeout.starts_with(b"HTTP/1.1 408"));
    drop(slow);

    let response = connection.operator_http(realm, &http).await;
    let reply = wire::Reply::parse_for(&request, successful_http_body(&response)).unwrap();
    assert_eq!(
        reply.changes().to_value(),
        serde_json::json!({"status":"changes","files":[
            {"path":"note","status":" M"},
            {"path":"added","status":"??"}
        ]})
    );
    use sodashitsu_tasks::machine_operator::project_git_worktree_diff as diff_wire;
    let diff_request = diff_wire::Request {
        query: diff_wire::Query {
            workspace_id,
            request_id,
            run_id: location.run,
            read_id: Id::parse(&id().to_string()).unwrap(),
            mode: sodashitsu_workspace_files::GitDiffMode::Unstaged,
            path: Some(sodashitsu_workspace_files::FilePath::parse("note").unwrap()),
        },
        claim: sodashitsu_tasks::machine_operator::Claim::new(*request.claim.bytes()).unwrap(),
    };
    let diff_http = json_post(diff_wire::PATH, &diff_request.encode().unwrap());
    assert!(
        connection
            .operator_http(foreign, &diff_http)
            .await
            .starts_with(b"HTTP/1.1 404")
    );
    assert!(
        connection
            .http(realm, &diff_http)
            .await
            .starts_with(b"HTTP/1.1 404")
    );
    let diff = connection.operator_http(realm, &diff_http).await;
    let diff = diff_wire::Reply::parse_for(&diff_request, successful_http_body(&diff)).unwrap();
    let diff = diff.diff().to_value();
    assert_eq!(diff["status"], "diff");
    let patch = diff["patch"].as_str().unwrap();
    assert!(patch.contains("diff --git a/note b/note"));
    assert!(patch.contains("+after"));
    assert!(!patch.contains("outside"));
    use sodashitsu_tasks::machine_operator::project_git_history as history_wire;
    let history_body = request.encode().unwrap();
    let history_http = json_post(history_wire::PATH, &history_body);
    assert_eq!(
        f.f.client
            .post(format!("{}{}", f.f.server.url(), history_wire::PATH))
            .header("cookie", &f.f.cookie)
            .header("content-type", "application/json")
            .body(history_body.clone())
            .send()
            .await
            .unwrap()
            .status(),
        404
    );
    let mut extra: serde_json::Value = serde_json::from_str(&history_body).unwrap();
    extra["revision"] = serde_json::json!("HEAD");
    let extra = json_post(history_wire::PATH, &extra.to_string());
    assert!(
        connection
            .operator_http(realm, &extra)
            .await
            .starts_with(b"HTTP/1.1 400")
    );
    let mut wrong_run = history_wire::Request::parse(history_body.as_bytes()).unwrap();
    wrong_run.query.run_id = Id::parse(&id().to_string()).unwrap();
    let wrong_run = json_post(history_wire::PATH, &wrong_run.encode().unwrap());
    assert!(
        connection
            .operator_http(realm, &wrong_run)
            .await
            .starts_with(b"HTTP/1.1 404")
    );
    let oversized = json_post(history_wire::PATH, &" ".repeat(REQUEST_BYTES + 1));
    assert!(
        connection
            .operator_http(realm, &oversized)
            .await
            .starts_with(b"HTTP/1.1 413")
    );
    assert!(
        connection
            .operator_http(foreign, &history_http)
            .await
            .starts_with(b"HTTP/1.1 404")
    );
    assert!(
        connection
            .http(realm, &history_http)
            .await
            .starts_with(b"HTTP/1.1 404")
    );
    let history = connection.operator_http(realm, &history_http).await;
    let history = history_wire::Reply::parse_for(&request, successful_http_body(&history)).unwrap();
    let history = history.history().to_value();
    let commits = history["commits"].as_array().unwrap();
    assert_eq!(commits.len(), 1);
    assert_eq!(commits[0]["id"], initial);
    assert_eq!(commits[0]["subject"], "initial");
    use sodashitsu_tasks::machine_operator::{Claim, project_git_commit_diff as commit_wire};
    use sodashitsu_workspace_files::GitObjectId;
    let commit_request = commit_wire::Request {
        query: commit_wire::Query {
            scope: wire::Query {
                workspace_id,
                request_id,
                run_id: location.run,
                read_id: Id::parse(&id().to_string()).unwrap(),
            },
            commit_id: GitObjectId::parse(&initial).unwrap(),
            path: None,
        },
        claim: Claim::new(*request.claim.bytes()).unwrap(),
    };
    let body = commit_request.encode().unwrap();
    let http_commit = json_post(commit_wire::PATH, &body);
    let response = connection.operator_http(realm, &http_commit).await;
    let decoded = commit_wire::Reply::parse_for(&commit_request, successful_http_body(&response))
        .unwrap()
        .diff()
        .to_value();
    assert_eq!(decoded["status"], "diff");
    let patch = decoded["patch"].as_str().unwrap();
    assert!(patch.contains("+before") && !patch.contains("outside"));
    assert!(
        connection
            .operator_http(foreign, &http_commit)
            .await
            .starts_with(b"HTTP/1.1 404")
    );
    assert!(
        connection
            .http(realm, &http_commit)
            .await
            .starts_with(b"HTTP/1.1 404")
    );
    for (field, value, expected) in [
        ("run_id", serde_json::json!(id()), &b"HTTP/1.1 404"[..]),
        ("path", serde_json::json!("../b"), &b"HTTP/1.1 400"[..]),
        ("commit_id", serde_json::json!("HEAD"), &b"HTTP/1.1 400"[..]),
        (
            "path",
            serde_json::json!("x".repeat(commit_wire::REQUEST_BYTES)),
            &b"HTTP/1.1 413"[..],
        ),
    ] {
        let mut input: serde_json::Value = serde_json::from_str(&body).unwrap();
        input[field] = value;
        let malformed = json_post(commit_wire::PATH, &input.to_string());
        assert!(
            connection
                .operator_http(realm, &malformed)
                .await
                .starts_with(expected)
        );
    }
    let shared = f.shared();
    let one = shared.git_history.reserve_project_git().unwrap();
    let two = shared.git_history.reserve_project_git().unwrap();
    for request in [&http, &diff_http, &history_http, &http_commit] {
        assert!(
            connection
                .operator_http(realm, request)
                .await
                .starts_with(b"HTTP/1.1 429")
        );
    }
    drop((one, two));

    for request in [&http, &diff_http, &history_http, &http_commit] {
        let (observed, release) = shared
            .extensions
            .tasks()
            .unwrap()
            .pause_next_operator_observation();
        let mut query = Box::pin(connection.operator_http(realm, request));
        tokio::select! {
            reply = &mut query => panic!("Git observation published before verifying metadata: {reply:?}"),
            entered = tokio::time::timeout(Duration::from_secs(1), observed) => entered.unwrap().unwrap(),
        }
        let git_dir = root.join(".git");
        let original = root.join("original-git");
        fs::rename(&git_dir, &original).unwrap();
        fs::create_dir(&git_dir).unwrap();
        release.send(()).unwrap();
        assert!(
            query.await.starts_with(b"HTTP/1.1 409"),
            "the previous .git directory no longer authorizes its result"
        );
        fs::remove_dir(&git_dir).unwrap();
        fs::rename(original, git_dir).unwrap();
        assert!(
            connection
                .operator_http(realm, request)
                .await
                .starts_with(b"HTTP/1.1 200")
        );
    }

    let slow_git = root.join("slow-git");
    fs::write(&slow_git, b"#!/bin/sh\nexec /bin/sleep 30\n").unwrap();
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(&slow_git, fs::Permissions::from_mode(0o700)).unwrap();
    let tasks = shared.extensions.tasks().unwrap();
    for query in [&diff_http, &history_http, &http_commit] {
        let (spawned, release) = shared
            .git_history
            .pause_next_project_git_child(slow_git.clone());
        let pid = {
            let query = connection.operator_http(realm, query);
            tokio::pin!(query);
            let pid = tokio::select! {
                reply = &mut query => panic!("Git unexpectedly returned before spawning the child: {reply:?}"),
                child = tokio::time::timeout(Duration::from_secs(1), spawned) => child.unwrap().unwrap(),
            };
            assert!(query.await.starts_with(b"HTTP/1.1 503"));
            pid
        };
        let process_entry = std::path::PathBuf::from(format!("/proc/{pid}"));
        assert!(process_entry.exists());
        assert_eq!(tasks.operator_file_slots_for_test(), 1);
        let spare = shared.git_history.reserve_project_git().unwrap();
        assert!(matches!(
            shared.git_history.reserve_project_git(),
            Err(crate::runtime::Error::Busy)
        ));
        drop(spare);
        release.send(()).unwrap();
        tokio::time::timeout(Duration::from_secs(2), async {
            while process_entry.exists() || tasks.operator_file_slots_for_test() != 2 {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap();
        let one = shared.git_history.reserve_project_git().unwrap();
        let two = shared.git_history.reserve_project_git().unwrap();
        drop((one, two));
    }

    {
        let (observed, release) = tasks.pause_after_next_operator_git_metadata();
        let read = connection.operator_http(realm, &diff_http);
        tokio::pin!(read);
        tokio::select! {
            reply = &mut read => panic!("published before the Git metadata verification: {reply:?}"),
            entered = tokio::time::timeout(Duration::from_secs(1), observed) => entered.unwrap().unwrap(),
        }
        let original = root.join("old-project");
        fs::rename(&project, &original).unwrap();
        fs::create_dir(&project).unwrap();
        release.send(()).unwrap();
        assert!(
            read.await.starts_with(b"HTTP/1.1 409"),
            "the fixed project name must still match after Git metadata verification"
        );
        fs::remove_dir(&project).unwrap();
        fs::rename(original, &project).unwrap();
    }
    for request in [&http, &diff_http, &history_http, &http_commit] {
        assert!(
            connection
                .operator_http(realm, request)
                .await
                .starts_with(b"HTTP/1.1 404"),
            "the observed project replacement retired the request"
        );
    }
    let other_request = Id::parse(requests[1]["request_id"].as_str().unwrap()).unwrap();
    let (claim, location) = connection
        .launch_operator(realm, workspace_id, other_request)
        .await;
    let mut query = commit_request.query;
    query.scope.request_id = other_request;
    query.scope.run_id = location.run;
    query.scope.read_id = Id::parse(&id().to_string()).unwrap();
    let request = commit_wire::Request { query, claim };
    let read = json_post(commit_wire::PATH, &request.encode().unwrap());
    assert!(
        connection
            .operator_http(realm, &read)
            .await
            .starts_with(b"HTTP/1.1 200")
    );
    let (observed, release) = tasks.pause_after_next_operator_git_metadata();
    {
        let check = connection.operator_http(realm, &read);
        tokio::pin!(check);
        tokio::select! {
            reply = &mut check => panic!("Commit diff was published before fixed-project verification: {reply:?}"),
            entered = tokio::time::timeout(Duration::from_secs(1), observed) => entered.unwrap().unwrap(),
        }
        let original = root.join("previous-project");
        fs::rename(&project, &original).unwrap();
        fs::create_dir(&project).unwrap();
        release.send(()).unwrap();
        assert!(check.await.starts_with(b"HTTP/1.1 409"));
        fs::remove_dir(&project).unwrap();
        fs::rename(original, &project).unwrap();
    }
    assert!(
        connection
            .operator_http(realm, &read)
            .await
            .starts_with(b"HTTP/1.1 404")
    );
    connection.finish().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn operator_project_git_history_rechecks_an_absent_repository() {
    use crate::runtime::git_history::tests::fixture_git;
    use sodashitsu_tasks::{Id, machine_operator::project_git_history as wire};
    use std::time::Duration;

    let (fixture, requests) = AgentHttpFixture::with_operator_requests().await;
    let f = Fixture::from_http(fixture).await;
    let mut connection = f.connection().await;
    let realm = connection.realm(Role::TerminalClient).await.realm_id;
    let workspace_id = Id::parse(&f.f.workspace.to_string()).unwrap();
    let request_id = Id::parse(requests[0]["request_id"].as_str().unwrap()).unwrap();
    let (claim, location) = connection
        .launch_operator(realm, workspace_id, request_id)
        .await;
    let request = wire::Request {
        query: wire::Query {
            workspace_id,
            request_id,
            run_id: location.run,
            read_id: Id::parse(&id().to_string()).unwrap(),
        },
        claim,
    };
    let http = json_post(wire::PATH, &request.encode().unwrap());
    let response = connection.operator_http(realm, &http).await;
    let reply = wire::Reply::parse_for(&request, successful_http_body(&response)).unwrap();
    assert_eq!(reply.history().to_value()["status"], "not_repository");

    let tasks = f.shared().extensions.tasks().unwrap().clone();
    let (observed, release) = tasks.pause_next_operator_observation();
    {
        let query = connection.operator_http(realm, &http);
        tokio::pin!(query);
        tokio::select! {
            reply = &mut query => panic!("History was published before its repository recheck: {reply:?}"),
            entered = tokio::time::timeout(Duration::from_secs(1), observed) => entered.unwrap().unwrap(),
        }
        fixture_git(&f.f.root, &["init", "-b", "main"]);
        release.send(()).unwrap();
        assert!(query.await.starts_with(b"HTTP/1.1 409"));
    }
    let response = connection.operator_http(realm, &http).await;
    let reply = wire::Reply::parse_for(&request, successful_http_body(&response)).unwrap();
    assert_eq!(
        reply.history().to_value(),
        serde_json::json!({"status":"history","commits":[],"truncated":false})
    );
    // Revisit the absence race through the commit-diff adapter as well.
    std::fs::rename(f.f.root.join(".git"), f.f.root.join("saved-metadata")).unwrap();
    use sodashitsu_tasks::machine_operator::{Claim, project_git_commit_diff as commit_wire};
    use sodashitsu_workspace_files::GitObjectId;
    let diff_request = commit_wire::Request {
        query: commit_wire::Query {
            scope: request.query,
            commit_id: GitObjectId::parse(&"a".repeat(40)).unwrap(),
            path: None,
        },
        claim: Claim::new(*request.claim.bytes()).unwrap(),
    };
    let diff_http = json_post(commit_wire::PATH, &diff_request.encode().unwrap());
    let response = connection.operator_http(realm, &diff_http).await;
    let reply =
        commit_wire::Reply::parse_for(&diff_request, successful_http_body(&response)).unwrap();
    assert_eq!(reply.diff().to_value()["status"], "not_repository");
    let (observed, release) = tasks.pause_next_operator_observation();
    {
        let query = connection.operator_http(realm, &diff_http);
        tokio::pin!(query);
        tokio::select! {
            reply = &mut query => panic!("Commit diff published before rechecking repository absence: {reply:?}"),
            entered = tokio::time::timeout(Duration::from_secs(1), observed) => entered.unwrap().unwrap(),
        }
        fixture_git(&f.f.root, &["init", "-b", "main"]);
        release.send(()).unwrap();
        assert!(query.await.starts_with(b"HTTP/1.1 409"));
    }
    let response = connection.operator_http(realm, &diff_http).await;
    let reply =
        commit_wire::Reply::parse_for(&diff_request, successful_http_body(&response)).unwrap();
    assert_eq!(reply.diff().to_value()["status"], "commit_not_found");

    let project = f.f.root.join("project");
    let original = f.f.root.join("old-project");
    let (observed, release) = tasks.pause_after_next_operator_git_metadata();
    {
        let query = connection.operator_http(realm, &http);
        tokio::pin!(query);
        tokio::select! {
            reply = &mut query => panic!("History was published before fixed-project verification: {reply:?}"),
            entered = tokio::time::timeout(Duration::from_secs(1), observed) => entered.unwrap().unwrap(),
        }
        std::fs::rename(&project, &original).unwrap();
        std::fs::create_dir(&project).unwrap();
        release.send(()).unwrap();
        assert!(query.await.starts_with(b"HTTP/1.1 409"));
    }
    std::fs::remove_dir(&project).unwrap();
    std::fs::rename(original, project).unwrap();
    assert!(
        connection
            .operator_http(realm, &http)
            .await
            .starts_with(b"HTTP/1.1 404")
    );
    connection.finish().await;
    f.finish().await;
}

#[tokio::test]
async fn actual_terminal_bridge_cannot_manage_or_watch_local_schedules() {
    use futures_util::{SinkExt, StreamExt};
    use tokio_tungstenite::tungstenite::{
        Message, client::IntoClientRequest, protocol::frame::coding::CloseCode,
    };

    let fixture = Fixture::new().await;
    let shared = fixture.shared();
    let initial = shared.schedules.snapshot().revision();
    let mut connection = fixture.connection().await;
    let realm = connection.realm(Role::TerminalClient).await.realm_id;
    let path = "/api/v1/schedules";
    let input = serde_json::json!({
        "label":"denied", "enabled":false, "timeout_seconds":5,
        "trigger":{"kind":"once","at_ms":0},
        "action":{"kind":"command","workspace_id":fixture.f.workspace,"command":"true"}
    });
    let response = connection
        .http(realm, &json_post(path, &input.to_string()))
        .await;
    assert!(response.starts_with(b"HTTP/1.1 404 "));
    let response = connection
        .http(
            realm,
            "GET /api/v1/schedules HTTP/1.1\r\nHost: machine.invalid\r\nConnection: close\r\n\r\n",
        )
        .await;
    assert!(response.starts_with(b"HTTP/1.1 404 "));
    let stream = connection.open(realm, ChannelKind::Ws).await;
    let mut request = "ws://machine.invalid/api/v1/ws"
        .into_client_request()
        .unwrap();
    request
        .headers_mut()
        .insert("sec-websocket-protocol", "soda.v1".parse().unwrap());
    let (mut socket, _) = tokio_tungstenite::client_async(request, stream)
        .await
        .unwrap();
    let welcome = socket.next().await.unwrap().unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(welcome.to_text().unwrap()).unwrap()["event"],
        "welcome"
    );
    socket
        .send(Message::Text(
            r#"{"id":1,"method":"schedules_subscribe"}"#.into(),
        ))
        .await
        .unwrap();
    let closed = socket.next().await.unwrap().unwrap();
    assert!(matches!(closed, Message::Close(Some(frame)) if frame.code == CloseCode::Policy));
    assert_eq!(shared.schedules.snapshot().revision(), initial);

    drop((socket, shared));
    connection.finish().await;
    fixture.finish().await;
}

#[tokio::test]
async fn graph_read_rejects_a_current_remote_terminal_actor() {
    use futures_util::{SinkExt, StreamExt};
    use serde_json::{Value, json};
    use tokio_tungstenite::tungstenite::Message;

    let fixture = Fixture::new().await;
    let mut connection = fixture.connection().await;
    let remote = connection.realm(Role::TerminalClient).await;
    let (mut socket, _) = connection.open_websocket(remote.realm_id).await;
    socket
        .send(Message::Text(
            json!({"id":1,"method":"graph_read"}).to_string().into(),
        ))
        .await
        .unwrap();
    let frame = tokio::time::timeout(std::time::Duration::from_secs(4), socket.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let reply: Value = serde_json::from_str(frame.to_text().unwrap()).unwrap();
    assert_eq!(reply["id"], 1);
    assert_eq!(reply["error"]["code"], "authentication_required");
    drop((socket, connection));
    fixture.finish().await;
}

#[tokio::test]
async fn workspace_organization_web_arrangement_plan_and_transfer_reject_bridge_fixed_grant() {
    use crate::runtime::{Error, panes::Operation};
    use sodashitsu_protocol::local_tui::{
        ArrangementReply, ArrangementRequest, ArrangementScreen, PaneManagementRejection,
        TransferRejection, TransferReply, TransferRequest,
    };
    let f = Fixture::new().await;
    let peer = f.peer().await;
    let link = id();
    let realm = f
        .realms
        .open(&peer.proof, link, Role::TerminalClient)
        .unwrap();
    let secret = f
        .realms
        .actor(link, realm.realm_id)
        .unwrap()
        .secret()
        .unwrap();
    let shared = f.shared();
    let normal = shared.clients.register(&shared.auth, f.f.secret()).unwrap();
    let normal_grant = normal.grant(&shared.auth).unwrap();
    let doc = shared.panes.source().current().unwrap();
    let tab = doc.snapshot().workspaces[0].tabs[0].id;
    let captured = shared
        .panes
        .call(
            f.f.secret(),
            Operation::CaptureTransferScreen(f.f.workspace, tab, f.f.pane, normal_grant),
        )
        .await
        .unwrap();
    let screen: ArrangementScreen = serde_json::from_value(captured["screen"].clone()).unwrap();
    let lease = shared
        .clients
        .register(&shared.auth, secret.clone())
        .unwrap();
    let grant = lease.grant(&shared.auth).unwrap();
    assert!(!grant.is_normal_for(&shared.clients));
    assert!(matches!(
        shared
            .panes
            .call(
                secret.clone(),
                Operation::CaptureTransferScreen(f.f.workspace, tab, f.f.pane, grant.clone(),)
            )
            .await,
        Err(Error::Unauthorized)
    ));
    let reply: TransferReply = serde_json::from_value(
        shared
            .panes
            .call(
                secret.clone(),
                Operation::TransferTerminalPane(
                    TransferRequest::Begin {
                        screen: screen.clone(),
                    },
                    grant.clone(),
                ),
            )
            .await
            .unwrap(),
    )
    .unwrap();
    assert!(matches!(
        reply,
        TransferReply::Rejected {
            code: TransferRejection::Unauthorized
        }
    ));
    let reply: ArrangementReply = serde_json::from_value(
        shared
            .panes
            .call(
                secret.clone(),
                Operation::ArrangeTerminalPane(ArrangementRequest::Begin { screen }, grant),
            )
            .await
            .unwrap(),
    )
    .unwrap();
    assert!(matches!(
        reply,
        ArrangementReply::Rejected {
            code: PaneManagementRejection::Unauthorized
        }
    ));
    let organization = sodashitsu_protocol::workspace_organization::Request::CreateGroup {
        group_id: id(),
        label: "bridge denied".into(),
    };
    assert!(matches!(
        shared
            .panes
            .call(
                secret.clone(),
                Operation::WorkspaceOrganization(organization)
            )
            .await,
        Err(Error::Unauthorized)
    ));
    let cookie = format!("{}={}", shared.auth.cookies().as_str(), secret.expose());
    for path in [
        sodashitsu_protocol::workspace_organization::PATH,
        "/api/v1/terminal/move-pane/screen",
        "/api/v1/terminal/move-pane",
        "/api/v1/terminal/arrange-pane",
    ] {
        let response =
            f.f.client
                .post(format!("{}{path}", f.f.server.url()))
                .header("cookie", &cookie)
                .header("soda-connection-id", lease.id().to_string())
                .header("content-type", "application/json")
                .body("{}")
                .send()
                .await
                .unwrap();
        assert_eq!(response.status(), 401);
    }
    drop(lease);
    drop(normal);
    f.realms.close(link, realm.realm_id).unwrap();
    drop(peer);
    f.finish().await;
}

#[cfg(target_os = "linux")]
#[path = "service_tests/graph_agent.rs"]
mod graph_agent;
