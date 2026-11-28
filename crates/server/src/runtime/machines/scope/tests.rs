use super::*;
use crate::{
    auth::{Command, Reply},
    runtime::{
        auth_command, bridge::test_client, http::AgentHttpFixture, lifecycle::ConnectionGrant,
        machines::link,
    },
};
use futures_util::StreamExt;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, tungstenite::client::IntoClientRequest};

mod conversation;
mod history;
mod machine_launch;
mod pane_questions;
mod preview_remote;
mod transfer;
fn id() -> Uuid {
    sodashitsu_domain::new_id().unwrap()
}
fn caller(f: &AgentHttpFixture) -> CallerGrant {
    CallerGrant::new(
        f.server.shared.auth.clone(),
        f.server.shared.clients.clone(),
        f.secret(),
    )
    .unwrap()
}
async fn other(f: &AgentHttpFixture) -> CallerGrant {
    let Reply::Login {
        session_id: Some(secret),
    } = auth_command(
        &f.server.shared.auth,
        Command::Login {
            token: f.token.clone(),
        },
    )
    .await
    .unwrap()
    else {
        panic!("login")
    };
    CallerGrant::new(
        f.server.shared.auth.clone(),
        f.server.shared.clients.clone(),
        secret,
    )
    .unwrap()
}
async fn attach(f: &AgentHttpFixture) -> (Handle, link::WireOwner) {
    let (peer, caps, nonce, mux, owner, incoming) = test_client::attach(f.config.state_dir.clone())
        .await
        .unwrap();
    link::start_wire(peer, caps, nonce, mux, owner, incoming).unwrap()
}
async fn settled(registry: &Registry, scope: Uuid) {
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            if !registry.0.entries.lock().unwrap().contains_key(&scope) {
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
}
async fn get(pin: &Pin, caller: &CallerGrant) -> Vec<u8> {
    let mut stream = pin.open(caller, ChannelKind::Http).await.unwrap();
    stream
        .write_all(
            b"GET /api/v1/state HTTP/1.1\r\nHost: machine.invalid\r\nConnection: close\r\n\r\n",
        )
        .await
        .unwrap();
    stream.shutdown().await.unwrap();
    let mut bytes = vec![];
    tokio::time::timeout(
        Duration::from_secs(3),
        stream.take(128 * 1024).read_to_end(&mut bytes),
    )
    .await
    .unwrap()
    .unwrap();
    bytes
}

async fn screen(
    fixture: &AgentHttpFixture,
    caller: &CallerGrant,
) -> (
    WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>,
    ConnectionGrant,
) {
    let mut upgrade = format!("ws://{}/api/v1/ws", fixture.server.address())
        .into_client_request()
        .unwrap();
    for (name, value) in [
        ("cookie", fixture.cookie.as_str()),
        ("origin", &fixture.server.url()),
        ("sec-websocket-protocol", "soda.v1"),
    ] {
        upgrade.headers_mut().insert(name, value.parse().unwrap());
    }
    let (mut socket, _) = tokio_tungstenite::connect_async(upgrade).await.unwrap();
    let welcome = tokio::time::timeout(Duration::from_secs(3), socket.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let welcome: serde_json::Value = serde_json::from_str(welcome.to_text().unwrap()).unwrap();
    assert_eq!(welcome["event"], "welcome");
    let id = Uuid::parse_str(welcome["connection_id"].as_str().unwrap()).unwrap();
    (socket, caller.connection(id).unwrap())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_operator_relay_checks_selected_scope_screen_and_physical_send() {
    use crate::runtime::machines::proxy::OperatorFailure;
    use serde_json::{Value, json};
    use sodashitsu_tasks::{Id, machine_operator as wire};

    let a = AgentHttpFixture::new().await;
    let b = AgentHttpFixture::with_project().await;
    let grant = caller(&a);
    let other = other(&a).await;
    let (link, mut owner) = attach(&b).await;
    let service = a.server.shared.machines.get().unwrap();
    let pin = service
        .scopes
        .open(&grant, &Epoch::new(id()).unwrap(), link.clone())
        .await
        .unwrap();
    let workspace_id = Id::parse(&b.workspace.to_string()).unwrap();
    let list = wire::Request::List {
        workspace_id,
        after_request_id: None,
    };
    let claim = wire::Request::Claim {
        workspace_id,
        request_id: Id::parse(&id().to_string()).unwrap(),
    };
    assert!(matches!(
        service.relay.operator(&pin, &grant, &claim, None).await,
        Err(OperatorFailure::Before(Error::Unauthorized))
    ));
    assert!(matches!(
        service.relay.operator(&pin, &other, &list, None).await,
        Err(OperatorFailure::Before(Error::Unauthorized))
    ));

    let (mut socket, screen) = screen(&a, &grant).await;
    assert!(matches!(
        service
            .relay
            .operator(&pin, &grant, &claim, Some(&screen))
            .await,
        Err(OperatorFailure::Refused(Error::NotFound))
    ));
    socket.close(None).await.unwrap();
    tokio::time::timeout(Duration::from_secs(3), async {
        while screen.check().is_ok() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    assert!(matches!(
        service
            .relay
            .operator(&pin, &grant, &claim, Some(&screen))
            .await,
        Err(OperatorFailure::Before(Error::Unauthorized))
    ));

    let post = || {
        a.client.post(format!(
            "{}/api/v1/work/machine-extension-operator-requests",
            a.server.url()
        ))
    };
    let mut body =
        json!({"scope_id":pin.id(), "connection_id":pin.connection(), "workspace_id":workspace_id});
    assert_eq!(post().json(&body).send().await.unwrap().status(), 401);
    let actual = post()
        .header("cookie", &a.cookie)
        .json(&body)
        .send()
        .await
        .unwrap();
    assert_eq!(actual.status(), 200);
    assert_eq!(actual.headers()["cache-control"], "no-store");
    assert_eq!(
        actual.json::<Value>().await.unwrap(),
        json!({"requests":[],"next_after_request_id":null})
    );
    body["connection_id"] = json!(id());
    assert_eq!(
        post()
            .header("cookie", &a.cookie)
            .json(&body)
            .send()
            .await
            .unwrap()
            .status(),
        409
    );
    body["action"] = json!("claim");
    assert_eq!(
        post()
            .header("cookie", &a.cookie)
            .json(&body)
            .send()
            .await
            .unwrap()
            .status(),
        400
    );
    let generic = a
        .client
        .post(format!(
            "{}/api/v1/machine-channels/{}{}",
            a.server.url(),
            pin.id(),
            wire::PATH
        ))
        .header("cookie", &a.cookie)
        .header("soda-machine-connection-id", pin.connection().to_string())
        .header("content-type", "application/json")
        .body(list.encode().unwrap())
        .send()
        .await
        .unwrap();
    assert_eq!(generic.status(), 404);

    let (observed, release) = b
        .server
        .shared
        .extensions
        .tasks()
        .unwrap()
        .pause_next_operator_observation();
    let stop_after_body = async {
        observed.await.unwrap();
        link.stop();
        release.send(()).unwrap();
    };
    let (lost, ()) = tokio::join!(
        service.relay.operator(&pin, &grant, &list, None),
        stop_after_body
    );
    assert!(matches!(lost, Err(OperatorFailure::Unconfirmed)));
    assert!(matches!(
        service.relay.operator(&pin, &grant, &list, None).await,
        Err(OperatorFailure::Before(Error::Closed | Error::Conflict))
    ));
    assert!(owner.wait().await.complete);
    a.finish().await;
    b.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_operator_relay_never_replays_a_committed_claim_when_its_reply_is_lost() {
    use crate::runtime::machines::proxy::OperatorFailure;
    use sodashitsu_tasks::{
        Id,
        extension_operator::{PromptOutcome, State, Summary},
        machine_operator::{Claim, PromptRunId, Reply, Request},
        operator::{Activation, Location},
    };
    use std::sync::atomic::Ordering;

    let a = AgentHttpFixture::new().await;
    let (b, requests) = AgentHttpFixture::with_operator_requests().await;
    let expected = Summary::from_value(requests[0].clone()).unwrap();
    let lost_id = Id::parse(requests[1]["request_id"].as_str().unwrap()).unwrap();
    let workspace_id = expected.workspace_id;
    let caller = caller(&a);
    let (mut socket, screen) = screen(&a, &caller).await;
    let (link, mut owner) = attach(&b).await;
    let service = a.server.shared.machines.get().unwrap();
    let pin = service
        .scopes
        .open(&caller, &Epoch::new(id()).unwrap(), link.clone())
        .await
        .unwrap();
    let first = Request::Claim {
        workspace_id,
        request_id: expected.request_id,
    };
    let Reply::Claimed {
        request,
        instruction,
        claim,
    } = service
        .relay
        .operator(&pin, &caller, &first, Some(&screen))
        .await
        .unwrap()
    else {
        panic!("A must receive a correlated claim from B");
    };
    assert_eq!(request, expected);
    assert_eq!(instruction.as_str(), "original operator instruction");
    let claim_bytes = *claim.bytes();
    let check = Request::Check {
        workspace_id,
        request_id: expected.request_id,
        claim,
    };
    assert!(
        matches!(service.relay.operator(&pin, &caller, &check, Some(&screen)).await,
        Ok(Reply::Current { request_id, .. }) if request_id == expected.request_id)
    );
    let native_id = || Id::parse(&id().to_string()).unwrap();
    let location = Location {
        workspace: native_id(),
        tab: native_id(),
        pane: native_id(),
        run: native_id(),
    };
    let activation = Request::Finish {
        workspace_id,
        request_id: expected.request_id,
        claim: Claim::new(claim_bytes).unwrap(),
        result: Activation::Launched(location),
    };
    assert!(matches!(
        service
            .relay
            .operator(&pin, &caller, &activation, None)
            .await,
        Ok(Reply::Finished { .. })
    ));
    let take = Request::TakePrompt {
        workspace_id,
        request_id: expected.request_id,
        run_id: PromptRunId(location.run),
        claim: Claim::new(claim_bytes).unwrap(),
    };
    assert!(matches!(
        service
            .relay
            .operator(&pin, &caller, &take, Some(&screen))
            .await,
        Err(OperatorFailure::Before(Error::Unauthorized))
    ));
    let stranger = other(&a).await;
    assert!(matches!(
        service.relay.operator(&pin, &stranger, &take, None).await,
        Err(OperatorFailure::Before(Error::Unauthorized))
    ));
    assert!(
        matches!(service.relay.operator(&pin, &caller, &take, None).await,
        Ok(Reply::Prompt { run_id, delivery: None, .. }) if run_id.0 == location.run)
    );

    let completed = Request::FinishPrompt {
        workspace_id,
        request_id: expected.request_id,
        run_id: PromptRunId(location.run),
        instruction_id: native_id(),
        claim: Claim::new(claim_bytes).unwrap(),
        result: PromptOutcome::Sent,
    };
    assert!(matches!(
        service
            .relay
            .operator(&pin, &caller, &completed, Some(&screen))
            .await,
        Err(OperatorFailure::Before(Error::Unauthorized))
    ));
    assert!(matches!(
        service
            .relay
            .operator(&pin, &stranger, &completed, None)
            .await,
        Err(OperatorFailure::Before(Error::Unauthorized))
    ));
    assert!(matches!(
        service
            .relay
            .operator(&pin, &caller, &completed, None)
            .await,
        Err(OperatorFailure::Refused(Error::NotFound))
    ));

    let (attempts, committed, resume) = b
        .server
        .shared
        .extensions
        .tasks()
        .unwrap()
        .pause_machine_claim_response(lost_id);
    let request = Request::Claim {
        workspace_id,
        request_id: lost_id,
    };
    {
        let result = service
            .relay
            .operator(&pin, &caller, &request, Some(&screen));
        tokio::pin!(result);
        let recorded = tokio::select! {
            outcome = &mut result => panic!("A got an outcome before the test cut the link: {outcome:?}"),
            recorded = tokio::time::timeout(Duration::from_secs(5), committed) => recorded.unwrap().unwrap(),
        };
        assert_eq!(recorded, (State::Claimed, false));
        link.stop();
        assert!(matches!(result.await, Err(OperatorFailure::Unconfirmed)));
    }
    let _ = resume.send(());
    assert!(owner.wait().await.complete);
    test_client::detached(&b.server, pin.realm()).await;
    let (next, mut next_owner) = attach(&b).await;
    service.scopes.resume(pin.id(), next.clone()).await.unwrap();
    let current = service.scopes.pin(&caller, pin.id()).unwrap();
    assert_ne!(current.connection(), pin.connection());
    assert_eq!(current.realm(), pin.realm());
    assert!(matches!(
        service.relay.operator(&pin, &caller, &take, None).await,
        Err(OperatorFailure::Before(Error::Closed | Error::Conflict))
    ));
    assert!(matches!(
        service.relay.operator(&current, &caller, &take, None).await,
        Err(OperatorFailure::Refused(Error::NotFound))
    ));
    let list = Request::List {
        workspace_id,
        after_request_id: None,
    };
    assert!(
        matches!(service.relay.operator(&current, &caller, &list, None).await,
        Ok(Reply::Listed { requests, .. }) if requests.is_empty())
    );
    assert_eq!(attempts.load(Ordering::Acquire), 1);
    next.stop();
    assert!(next_owner.wait().await.complete);
    socket.close(None).await.unwrap();
    a.finish().await;
    b.finish().await;
}

#[tokio::test]
async fn actual_scope_pins_authenticated_owner_epoch_peer_realm_and_runtime_without_summary_access()
{
    let a = AgentHttpFixture::new().await;
    let b = AgentHttpFixture::new().await;
    let grant = caller(&a);
    let stranger = other(&a).await;
    let foreign = caller(&b);
    let (h, mut wire) = attach(&b).await;
    let runtime = id();
    let (registry, owner) = Registry::new(runtime, a.server.shared.clients.clone()).unwrap();
    let epoch = Epoch::new(id()).unwrap();
    assert!(matches!(
        registry.open(&foreign, &epoch, h.clone()).await,
        Err(Error::Unauthorized)
    ));
    let pin = registry.open(&grant, &epoch, h.clone()).await.unwrap();
    assert_eq!(pin.runtime(), runtime);
    assert_eq!(pin.peer(), h.info().peer);
    assert_eq!(pin.machine(), epoch.machine());
    assert_eq!(pin.generation(), epoch.generation());
    assert!(pin.check(&stranger).is_err());
    assert!(registry.pin(&stranger, pin.id()).is_err());
    assert!(pin.check(&foreign).is_err());
    assert!(matches!(
        pin.open(&grant, ChannelKind::Summary).await,
        Err(Error::Unsupported)
    ));
    let same = registry.open(&grant, &epoch, h.clone()).await.unwrap();
    assert_eq!(same.id(), pin.id());
    assert_eq!(test_client::count(&b.server), 1);
    assert!(get(&pin, &grant).await.starts_with(b"HTTP/1.1 200"));
    assert!(owner.wait().await);
    assert!(pin.check(&grant).is_err());
    assert_eq!(test_client::count(&b.server), 0);
    h.stop();
    assert!(wire.wait().await.complete);
    b.finish().await;
    a.finish().await;
}
#[tokio::test]
async fn actual_logout_closes_only_owner_realm_and_preserves_other_owner_and_remote_pty() {
    let a = AgentHttpFixture::new().await;
    let b = AgentHttpFixture::new().await;
    let grant = caller(&a);
    let other = other(&a).await;
    let (h, mut wire) = attach(&b).await;
    let (registry, owner) = Registry::new(id(), a.server.shared.clients.clone()).unwrap();
    let epoch = Epoch::new(id()).unwrap();
    let pin = registry.open(&grant, &epoch, h.clone()).await.unwrap();
    let remaining = registry.open(&other, &epoch, h.clone()).await.unwrap();
    auth_command(
        &a.server.shared.auth,
        Command::Logout {
            session_id: grant.session(),
        },
    )
    .await
    .unwrap();
    assert!(pin.check(&grant).is_err());
    settled(&registry, pin.id()).await;
    assert_eq!(test_client::count(&b.server), 1);
    assert!(!h.is_closed());
    assert!(get(&remaining, &other).await.starts_with(b"HTTP/1.1 200"));
    let state: serde_json::Value = b
        .client
        .get(format!("{}/api/v1/panes/{}/status", b.server.url(), b.pane))
        .header("cookie", &b.cookie)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(state["run_id"], b.run.to_string());
    assert!(owner.wait().await);
    h.stop();
    assert!(wire.wait().await.complete);
    b.finish().await;
    a.finish().await;
}
#[tokio::test]
async fn actual_epoch_change_and_local_reset_close_old_scopes_and_never_reuse_generation() {
    let a = AgentHttpFixture::new().await;
    let b = AgentHttpFixture::new().await;
    let grant = caller(&a);
    let (h, mut wire) = attach(&b).await;
    let (registry, owner) = Registry::new(id(), a.server.shared.clients.clone()).unwrap();
    let epoch = Epoch::new(id()).unwrap();
    let old = registry.open(&grant, &epoch, h.clone()).await.unwrap();
    epoch.invalidate();
    assert!(old.check(&grant).is_err());
    assert!(registry.open(&grant, &epoch, h.clone()).await.is_err());
    settled(&registry, old.id()).await;
    let next = Epoch::new(epoch.machine()).unwrap();
    let new = registry.open(&grant, &next, h.clone()).await.unwrap();
    assert_ne!(old.id(), new.id());
    assert_ne!(old.generation(), new.generation());
    auth_command(&a.server.shared.auth, Command::ResetToken)
        .await
        .unwrap();
    assert!(new.check(&grant).is_err());
    settled(&registry, new.id()).await;
    assert_eq!(test_client::count(&b.server), 0);
    assert!(owner.wait().await);
    h.stop();
    assert!(wire.wait().await.complete);
    b.finish().await;
    a.finish().await;
}
#[tokio::test]
async fn actual_same_peer_resume_changes_only_current_binding_and_keeps_old_pin_closed() {
    let a = AgentHttpFixture::new().await;
    let b = AgentHttpFixture::new().await;
    let grant = caller(&a);
    let (h, mut wire) = attach(&b).await;
    let (registry, owner) = Registry::new(id(), a.server.shared.clients.clone()).unwrap();
    let epoch = Epoch::new(id()).unwrap();
    let old = registry.open(&grant, &epoch, h.clone()).await.unwrap();
    h.stop();
    assert!(wire.wait().await.complete);
    assert!(h.drained().await);
    test_client::detached(&b.server, old.realm()).await;
    let (next, mut next_wire) = attach(&b).await;
    registry.resume(old.id(), next.clone()).await.unwrap();
    let current = registry.pin(&grant, old.id()).unwrap();
    assert_eq!(current.id(), old.id());
    assert_eq!(current.realm(), old.realm());
    assert_eq!(current.peer(), old.peer());
    assert_ne!(current.connection(), old.connection());
    assert!(old.check(&grant).is_err());
    assert!(old.open(&grant, ChannelKind::Http).await.is_err());
    assert!(get(&current, &grant).await.starts_with(b"HTTP/1.1 200"));
    for _ in 0..14 {
        registry
            .open(&grant, &Epoch::new(id()).unwrap(), next.clone())
            .await
            .unwrap();
    }
    assert!(matches!(
        registry
            .open(&grant, &Epoch::new(id()).unwrap(), next.clone())
            .await,
        Err(Error::Busy)
    ));

    assert!(owner.wait().await);
    next.stop();
    assert!(next_wire.wait().await.complete);
    b.finish().await;
    a.finish().await;
}
#[tokio::test]
async fn actual_new_peer_cannot_receive_old_resume_capability_or_replace_old_scope() {
    let a = AgentHttpFixture::new().await;
    let b = AgentHttpFixture::new().await;
    let grant = caller(&a);
    let (h, mut wire) = attach(&a).await;
    let (foreign, mut foreign_wire) = attach(&b).await;
    let (registry, owner) = Registry::new(id(), a.server.shared.clients.clone()).unwrap();
    let epoch = Epoch::new(id()).unwrap();
    let old = registry.open(&grant, &epoch, h.clone()).await.unwrap();
    assert!(matches!(
        registry.resume(old.id(), foreign.clone()).await,
        Err(Error::Conflict)
    ));
    assert_eq!(test_client::count(&b.server), 0);
    let new = registry
        .open(&grant, &epoch, foreign.clone())
        .await
        .unwrap();
    assert_ne!(old.id(), new.id());
    assert_ne!(old.peer(), new.peer());
    assert!(owner.wait().await);
    h.stop();
    foreign.stop();
    assert!(wire.wait().await.complete);
    assert!(foreign_wire.wait().await.complete);
    b.finish().await;
    a.finish().await;
}

// Adversarial wire component: actual local authentication, no claimed B service.
struct Raw {
    socket: tokio::net::UnixStream,
    decoder: sodashitsu_machines::wire::Decoder,
    encoder: sodashitsu_machines::wire::Encoder,
    nonce: Uuid,
}
impl Raw {
    async fn read(&mut self) -> sodashitsu_machines::wire::Frame {
        tokio::time::timeout(
            Duration::from_secs(2),
            crate::runtime::bridge::io::read(&mut self.socket, &mut self.decoder),
        )
        .await
        .unwrap()
        .unwrap()
        .unwrap()
    }
    async fn send(&mut self, control: sodashitsu_machines::control::Control) {
        crate::runtime::bridge::io::write(
            &mut self.socket,
            &mut self.encoder,
            control.kind(),
            self.nonce,
            &control.encode().unwrap(),
        )
        .await
        .unwrap();
    }
    async fn ready(&mut self, remaining_ms: u64) -> Uuid {
        use sodashitsu_machines::control::Control;
        let frame = self.read().await;
        let Control::RealmOpen { request_id, role } = frame.control().unwrap() else {
            panic!("realm open")
        };
        assert_eq!(role, Role::TerminalClient);
        let realm_id = id();
        self.send(Control::RealmReady {
            request_id,
            role,
            realm_id,
            resume_token: sodashitsu_machines::ResumeToken::from_bytes([17; 32]),
            remaining_ms,
        })
        .await;
        realm_id
    }
    async fn acknowledge_close(&mut self, realm: Uuid) {
        use sodashitsu_machines::control::Control;
        let frame = self.read().await;
        let Control::RealmClose {
            request_id,
            realm_id,
        } = frame.control().unwrap()
        else {
            panic!("owned close")
        };
        assert_eq!(realm_id, realm);
        self.send(Control::RealmClosed {
            request_id,
            realm_id,
        })
        .await;
    }
}
fn raw(peer: Uuid) -> (Handle, link::WireOwner, Raw) {
    raw_with(peer, |stream| Box::new(stream)).0
}

fn raw_with(
    peer: Uuid,
    wrap: impl FnOnce(tokio::net::UnixStream) -> crate::runtime::bridge::io::BoxIo,
) -> (
    (Handle, link::WireOwner, Raw),
    crate::runtime::bridge::mux::Handle,
) {
    raw_with_capabilities(
        peer,
        vec!["workspace-v1".into(), "terminal-v1".into()],
        wrap,
    )
}

fn raw_with_capabilities(
    peer: Uuid,
    capabilities: Vec<String>,
    wrap: impl FnOnce(tokio::net::UnixStream) -> crate::runtime::bridge::io::BoxIo,
) -> (
    (Handle, link::WireOwner, Raw),
    crate::runtime::bridge::mux::Handle,
) {
    use sodashitsu_machines::wire::{Decoder, Encoder};
    let (a, b) = tokio::net::UnixStream::pair().unwrap();
    let nonce = id();
    let (mux, owner, incoming) =
        crate::runtime::bridge::mux::start(wrap(a), nonce, Decoder::new(), Encoder::new()).unwrap();
    let (handle, owner) =
        link::start_wire(peer, capabilities, nonce, mux.clone(), owner, incoming).unwrap();
    (
        (
            handle,
            owner,
            Raw {
                socket: b,
                decoder: Decoder::new(),
                encoder: Encoder::new(),
                nonce,
            },
        ),
        mux,
    )
}
#[tokio::test]
async fn caller_drop_after_acceptance_still_owns_late_ready_until_actual_close_ack() {
    let a = AgentHttpFixture::new().await;
    let grant = caller(&a);
    let (h, mut wire, mut raw) = raw(id());
    let (registry, owner) = Registry::new(id(), a.server.shared.clients.clone()).unwrap();
    let epoch = Epoch::new(id()).unwrap();
    let waiter = {
        let (r, c, e, h) = (registry.clone(), grant.clone(), epoch.clone(), h.clone());
        tokio::spawn(async move { r.open(&c, &e, h).await })
    };
    // The local accepted entry, not the caller future, owns the request.
    while registry.0.entries.lock().unwrap().is_empty() {
        tokio::task::yield_now().await;
    }
    waiter.abort();
    let _ = waiter.await;
    let realm = raw.ready(60_000).await;
    epoch.invalidate();
    raw.acknowledge_close(realm).await;
    assert!(owner.wait().await);
    assert_eq!(registry.0.slots.available_permits(), SCOPES);
    h.stop();
    drop(raw);
    assert!(wire.wait().await.complete);
    a.finish().await;
}
#[tokio::test]
async fn remote_absolute_ttl_closes_owned_scope_without_refresh_or_idle_poll() {
    let a = AgentHttpFixture::new().await;
    let grant = caller(&a);
    let (h, mut wire, mut raw) = raw(id());
    let (registry, owner) = Registry::new(id(), a.server.shared.clients.clone()).unwrap();
    let epoch = Epoch::new(id()).unwrap();
    let (pin, realm) = tokio::join!(registry.open(&grant, &epoch, h.clone()), raw.ready(200));
    let pin = pin.unwrap();
    // Reopening the same scope must not move its absolute expiry.
    let same = registry.open(&grant, &epoch, h.clone()).await.unwrap();
    assert_eq!(same.expires, pin.expires);
    raw.acknowledge_close(realm).await;
    settled(&registry, pin.id()).await;
    assert!(pin.check(&grant).is_err());
    assert!(owner.wait().await);
    h.stop();
    drop(raw);
    assert!(wire.wait().await.complete);
    a.finish().await;
}
#[tokio::test]
async fn unknown_creation_is_retained_and_never_replayed_on_same_peer_reconnect() {
    let a = AgentHttpFixture::new().await;
    let grant = caller(&a);
    let peer = id();
    let (h, mut wire, mut raw) = raw(peer);
    let (registry, owner) = Registry::new(id(), a.server.shared.clients.clone()).unwrap();
    let epoch = Epoch::new(id()).unwrap();
    let (result, ()) = tokio::join!(registry.open(&grant, &epoch, h.clone()), async {
        let _ = raw.read().await;
        drop(raw);
    });
    assert!(matches!(result, Err(Error::OutcomeUnknown)));
    assert!(wire.wait().await.complete);
    assert_eq!(registry.0.entries.lock().unwrap().len(), 1);
    let (next, mut next_wire, mut raw) = self::raw(peer);
    assert!(matches!(
        registry.open(&grant, &epoch, next.clone()).await,
        Err(Error::OutcomeUnknown)
    ));
    assert!(
        tokio::time::timeout(
            Duration::from_millis(30),
            crate::runtime::bridge::io::read(&mut raw.socket, &mut raw.decoder)
        )
        .await
        .is_err()
    );
    assert!(owner.wait().await);
    next.stop();
    drop(raw);
    assert!(next_wire.wait().await.complete);
    a.finish().await;
}
#[tokio::test]
async fn actual_terminal_budget_reserves_sixteenth_realm_for_separate_summary_role() {
    let a = AgentHttpFixture::new().await;
    let grant = caller(&a);
    let (h, mut wire) = attach(&a).await;
    let (registry, owner) = Registry::new(id(), a.server.shared.clients.clone()).unwrap();
    for _ in 0..15 {
        registry
            .open(&grant, &Epoch::new(id()).unwrap(), h.clone())
            .await
            .unwrap();
    }
    assert!(matches!(
        registry
            .open(&grant, &Epoch::new(id()).unwrap(), h.clone())
            .await,
        Err(Error::Busy)
    ));
    let summary = h.realm(Role::Summary).await.unwrap();
    assert_eq!(test_client::count(&a.server), 16);
    h.close_realm(summary.realm).await.unwrap();
    assert!(owner.wait().await);
    assert_eq!(test_client::count(&a.server), 0);
    h.stop();
    assert!(wire.wait().await.complete);
    a.finish().await;
}
#[tokio::test]
async fn new_peer_notification_revokes_old_pin_immediately_and_closes_actual_old_realm() {
    let a = AgentHttpFixture::new().await;
    let grant = caller(&a);
    let (h, mut wire) = attach(&a).await;
    let (registry, owner) = Registry::new(id(), a.server.shared.clients.clone()).unwrap();
    let epoch = Epoch::new(id()).unwrap();
    let old = registry.open(&grant, &epoch, h.clone()).await.unwrap();
    registry.peer_changed(&epoch, id());
    assert!(old.check(&grant).is_err());
    settled(&registry, old.id()).await;
    assert_eq!(test_client::count(&a.server), 0);
    assert!(owner.wait().await);
    h.stop();
    assert!(wire.wait().await.complete);
    a.finish().await;
}
#[tokio::test]
async fn global_sixty_four_scope_budget_is_retained_until_actual_revocation_settles() {
    let a = AgentHttpFixture::new().await;
    let grant = caller(&a);
    let (registry, owner) = Registry::new(id(), a.server.shared.clients.clone()).unwrap();
    let mut links = vec![];
    for count in [15, 15, 15, 15, 4] {
        let (h, wire, mut raw) = raw(id());
        let mut realms = vec![];
        for _ in 0..count {
            let epoch = Epoch::new(id()).unwrap();
            let (pin, realm) =
                tokio::join!(registry.open(&grant, &epoch, h.clone()), raw.ready(60_000));
            pin.unwrap();
            realms.push(realm);
        }
        links.push((h, wire, raw, realms));
    }
    assert_eq!(registry.0.slots.available_permits(), 0);
    assert!(matches!(
        registry
            .open(&grant, &Epoch::new(id()).unwrap(), links[4].0.clone())
            .await,
        Err(Error::Busy)
    ));
    owner.stop();
    // All cleanup jobs are accepted before any private peer confirms closure.
    tokio::task::yield_now().await;
    assert_eq!(registry.0.slots.available_permits(), 0);
    for (h, mut wire, mut raw, realms) in links {
        let mut remaining = realms;
        while !remaining.is_empty() {
            use sodashitsu_machines::control::Control;
            let frame = raw.read().await;
            let Control::RealmClose {
                request_id,
                realm_id,
            } = frame.control().unwrap()
            else {
                panic!("owned close")
            };
            let index = remaining.iter().position(|r| *r == realm_id).unwrap();
            remaining.swap_remove(index);
            raw.send(Control::RealmClosed {
                request_id,
                realm_id,
            })
            .await;
        }
        h.stop();
        drop(raw);
        assert!(wire.wait().await.complete);
    }
    assert!(owner.wait().await);
    assert_eq!(registry.0.slots.available_permits(), 64);
    a.finish().await;
}
#[tokio::test]
async fn invalidated_scope_never_adopts_a_late_opened_stream() {
    use sodashitsu_machines::control::Control;
    let a = AgentHttpFixture::new().await;
    let grant = caller(&a);
    let (h, mut wire, mut raw) = raw(id());
    let (registry, owner) = Registry::new(id(), a.server.shared.clients.clone()).unwrap();
    let epoch = Epoch::new(id()).unwrap();
    let (pin, _) = tokio::join!(registry.open(&grant, &epoch, h.clone()), raw.ready(60_000));
    let pin = pin.unwrap();
    let opening = {
        let (p, c) = (pin.clone(), grant.clone());
        tokio::spawn(async move { p.open(&c, ChannelKind::Http).await })
    };
    let frame = raw.read().await;
    let channel = frame.channel_id();
    let Control::Open { request_id, .. } = frame.control().unwrap() else {
        panic!("open")
    };
    epoch.invalidate();
    crate::runtime::bridge::io::write(
        &mut raw.socket,
        &mut raw.encoder,
        Control::Opened { request_id }.kind(),
        channel,
        &Control::Opened { request_id }.encode().unwrap(),
    )
    .await
    .unwrap();
    let rejected = opening.await.unwrap().is_err();
    // Joining the link is sufficient for cleanup here, not evidence of B service.
    h.stop();
    drop(raw);
    assert!(wire.wait().await.complete);
    assert!(owner.wait().await);
    a.finish().await;
    assert!(rejected, "invalidated late stream must not be adopted");
}
#[tokio::test]
async fn completed_stop_closes_admission_even_after_an_earlier_successful_authorization() {
    use std::{future::Future, task::Poll};
    let a = AgentHttpFixture::new().await;
    let grant = caller(&a);
    let (h, mut wire, mut raw) = raw(id());
    let (registry, owner) = Registry::new(id(), a.server.shared.clients.clone()).unwrap();
    let epoch = Epoch::new(id()).unwrap();
    let (entered, paused) = oneshot::channel();
    let (release, wait) = oneshot::channel();
    *registry.0.admission.lock().unwrap() = Some((entered, wait));
    let mut opening = Box::pin(registry.open(&grant, &epoch, h.clone()));
    assert!(std::future::poll_fn(|cx| Poll::Ready(opening.as_mut().poll(cx).is_pending())).await);
    paused.await.unwrap();
    assert!(owner.wait().await);
    release.send(()).unwrap();
    let outcome = std::future::poll_fn(|cx| Poll::Ready(opening.as_mut().poll(cx))).await;
    let rejected = matches!(outcome, Poll::Ready(Err(Error::Closed)));
    let no_post_shutdown_job = registry.0.slots.available_permits() == 64;
    drop(opening);
    assert!(owner.wait().await);
    let no_remote_request = tokio::time::timeout(
        Duration::from_millis(30),
        crate::runtime::bridge::io::read(&mut raw.socket, &mut raw.decoder),
    )
    .await
    .is_err();
    h.stop();
    drop(raw);
    assert!(wire.wait().await.complete);
    a.finish().await;
    assert!(
        rejected && no_post_shutdown_job && no_remote_request,
        "completed shutdown must close the actual admission boundary"
    );
}
#[tokio::test]
async fn logout_waits_for_occupied_control_slots_without_disconnecting_another_owner() {
    let a = AgentHttpFixture::new().await;
    let grant = caller(&a);
    let other = other(&a).await;
    let (h, mut wire) = attach(&a).await;
    let (registry, owner) = Registry::new(id(), a.server.shared.clients.clone()).unwrap();
    let epoch = Epoch::new(id()).unwrap();
    let leaving = registry.open(&grant, &epoch, h.clone()).await.unwrap();
    let remaining = registry.open(&other, &epoch, h.clone()).await.unwrap();
    let (paused, release) = h.pause_event();
    let mut normal = vec![];
    for _ in 0..32 {
        let h = h.clone();
        normal.push(tokio::spawn(async move { h.realm(Role::Summary).await }));
    }
    paused.await.unwrap();
    tokio::time::timeout(Duration::from_secs(2), async {
        while h.available_requests() != 0 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    auth_command(
        &a.server.shared.auth,
        Command::Logout {
            session_id: grant.session(),
        },
    )
    .await
    .unwrap();
    let mut phase = leaving.changed();
    while !matches!(*phase.borrow_and_update(), Phase::Closed) {
        phase.changed().await.unwrap();
    }
    tokio::task::yield_now().await;
    let unrelated_still_current = !h.is_closed() && remaining.check(&other).is_ok();
    release.send(()).unwrap();
    for job in normal {
        if let Ok(ready) = job.await.unwrap() {
            if !h.is_closed() {
                h.close_realm(ready.realm).await.unwrap();
            }
        }
    }
    settled(&registry, leaving.id()).await;
    let link_survived = !h.is_closed() && remaining.check(&other).is_ok();
    let response = if link_survived {
        get(&remaining, &other).await
    } else {
        vec![]
    };
    assert!(owner.wait().await);
    h.stop();
    assert!(wire.wait().await.complete);
    a.finish().await;
    assert!(
        unrelated_still_current && link_survived && response.starts_with(b"HTTP/1.1 200"),
        "temporary request pressure must retain only this owner's revocation"
    );
}

// Retain the actual IO object during destruction. No sleep is used to pretend
// that an admission-close notification means its underlying IO has joined.
struct HeldIo {
    socket: tokio::net::UnixStream,
    entered: Option<oneshot::Sender<()>>,
    release: std::sync::mpsc::Receiver<()>,
}
impl tokio::io::AsyncRead for HeldIo {
    fn poll_read(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &mut tokio::io::ReadBuf<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::pin::Pin::new(&mut self.socket).poll_read(cx, buf)
    }
}
impl tokio::io::AsyncWrite for HeldIo {
    fn poll_write(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &[u8],
    ) -> std::task::Poll<std::io::Result<usize>> {
        std::pin::Pin::new(&mut self.socket).poll_write(cx, buf)
    }
    fn poll_flush(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::pin::Pin::new(&mut self.socket).poll_flush(cx)
    }
    fn poll_shutdown(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::pin::Pin::new(&mut self.socket).poll_shutdown(cx)
    }
}
impl Drop for HeldIo {
    fn drop(&mut self) {
        let _ = self.entered.take().unwrap().send(());
        let _ = self.release.recv_timeout(Duration::from_secs(3));
    }
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn admission_close_does_not_publish_drained_until_actual_owned_io_ends() {
    use sodashitsu_machines::wire::{Decoder, Encoder};
    let (socket, peer) = tokio::net::UnixStream::pair().unwrap();
    let (entered, held) = oneshot::channel();
    let (release, wait) = std::sync::mpsc::channel();
    let nonce = id();
    let (mux, owner, incoming) = crate::runtime::bridge::mux::start(
        Box::new(HeldIo {
            socket,
            entered: Some(entered),
            release: wait,
        }),
        nonce,
        Decoder::new(),
        Encoder::new(),
    )
    .unwrap();
    let (handle, mut owner) = link::start_wire(id(), vec![], nonce, mux, owner, incoming).unwrap();
    handle.stop();
    held.await.unwrap();
    let retained = tokio::time::timeout(Duration::from_millis(30), handle.drained())
        .await
        .is_err();
    release.send(()).unwrap();
    let complete = owner.wait().await.complete;
    drop(peer);
    assert!(handle.drained().await && complete);
    assert!(
        retained,
        "admission closure must not return the actual IO ownership early"
    );
}
#[tokio::test]
async fn lost_resume_ack_retains_same_scope_and_fixed_capability_without_recreating_realm() {
    use sodashitsu_machines::{ResumeToken, control::Control};
    let a = AgentHttpFixture::new().await;
    let grant = caller(&a);
    let peer = id();
    let (h, mut wire, mut raw) = raw(peer);
    let (registry, owner) = Registry::new(id(), a.server.shared.clients.clone()).unwrap();
    let epoch = Epoch::new(id()).unwrap();
    let (pin, realm) = tokio::join!(registry.open(&grant, &epoch, h.clone()), raw.ready(60_000));
    let pin = pin.unwrap();
    h.stop();
    drop(raw);
    assert!(wire.wait().await.complete);
    let (next, mut next_wire, mut raw) = self::raw(peer);
    let (unknown, ()) = tokio::join!(registry.resume(pin.id(), next.clone()), async {
        let frame = raw.read().await;
        assert!(
            matches!(frame.control().unwrap(), Control::RealmResume { realm_id, .. } if realm_id == realm)
        );
        drop(raw); // B could have attached the realm, but its ACK is unconfirmed.
    });
    assert!(matches!(unknown, Err(Error::OutcomeUnknown)));
    assert!(next_wire.wait().await.complete);
    let retained = registry.0.entries.lock().unwrap().contains_key(&pin.id());
    // Record the assertion after actual cleanup even for the negative variant.
    if !retained {
        assert!(owner.wait().await);
        a.finish().await;
        assert!(
            retained,
            "unconfirmed resume must retain its original scope/capability"
        );
        return;
    }
    let (current, mut current_wire, mut raw) = self::raw(peer);
    let (resumed, ()) = tokio::join!(registry.resume(pin.id(), current.clone()), async {
        let frame = raw.read().await;
        let Control::RealmResume {
            request_id,
            realm_id,
            resume_token,
        } = frame.control().unwrap()
        else {
            panic!("resume must not create another realm")
        };
        assert_eq!(realm_id, realm);
        assert!(resume_token.matches(&ResumeToken::from_bytes([17; 32])));
        raw.send(Control::RealmReady {
            request_id,
            realm_id,
            resume_token,
            role: Role::TerminalClient,
            remaining_ms: 55_000,
        })
        .await;
    });
    resumed.unwrap();
    let same = registry.pin(&grant, pin.id()).unwrap();
    assert_eq!(same.realm(), realm);
    assert_eq!(same.id(), pin.id());
    assert!(pin.check(&grant).is_err());
    let (complete, ()) = tokio::join!(owner.wait(), raw.acknowledge_close(realm));
    assert!(complete);
    current.stop();
    drop(raw);
    assert!(current_wire.wait().await.complete);
    a.finish().await;
}

#[tokio::test]
async fn resume_ack_after_original_grace_closes_adopted_realm_without_reactivating_scope() {
    use sodashitsu_machines::control::Control;
    let a = AgentHttpFixture::new().await;
    let grant = caller(&a);
    let peer = id();
    let (first, mut owner, mut peer_io) = raw(peer);
    let (registry, scopes) = Registry::new(id(), a.server.shared.clients.clone()).unwrap();
    let epoch = Epoch::new(id()).unwrap();
    let (pin, realm) = tokio::join!(
        registry.open(&grant, &epoch, first.clone()),
        peer_io.ready(120_000)
    );
    let pin = pin.unwrap();
    let mut phase = pin.changed();
    first.stop();
    drop(peer_io);
    assert!(owner.wait().await.complete);
    phase
        .wait_for(|phase| matches!(phase, Phase::Detached))
        .await
        .unwrap();

    tokio::time::pause();
    tokio::time::advance(DETACHED_GRACE - Duration::from_secs(1)).await;
    let (next, mut next_owner, mut peer_io) = raw(peer);
    let (resumed, ()) = tokio::join!(registry.resume(pin.id(), next.clone()), async {
        let Control::RealmResume {
            request_id,
            realm_id,
            resume_token,
        } = peer_io.read().await.control().unwrap()
        else {
            panic!("existing realm must be resumed");
        };
        assert_eq!(realm_id, realm);
        tokio::time::advance(Duration::from_secs(2)).await;
        peer_io
            .send(Control::RealmReady {
                request_id,
                realm_id,
                resume_token,
                role: Role::TerminalClient,
                remaining_ms: 55_000,
            })
            .await;
    });
    tokio::time::resume();
    let refused = matches!(resumed, Err(Error::Closed)) && registry.pin(&grant, pin.id()).is_err();
    let (complete, ()) = tokio::join!(scopes.wait(), peer_io.acknowledge_close(realm));
    next.stop();
    drop(peer_io);
    assert!(next_owner.wait().await.complete);
    a.finish().await;
    assert!(refused && complete);
}

#[derive(Clone, Copy)]
enum ProxyPeer {
    CloseBefore,
    CloseAfter,
    ReplyUnavailable,
}

async fn proxy_peer_reply(behavior: ProxyPeer, mutating: bool) {
    use crate::runtime::machines::proxy::{Failure, Relay};
    use axum::{body::Body, http::Request};
    use sodashitsu_machines::{control::Control, wire::Kind};

    let a = AgentHttpFixture::new().await;
    let grant = caller(&a);
    let (handle, mut wire, mut transport) = raw(id());
    let (registry, scopes) = Registry::new(id(), a.server.shared.clients.clone()).unwrap();
    let epoch = Epoch::new(id()).unwrap();
    let (scope, expected_realm) = tokio::join!(
        registry.open(&grant, &epoch, handle.clone()),
        transport.ready(60_000)
    );
    let scope = scope.unwrap();
    let service = a.server.shared.machines.get().unwrap();
    let relay = Relay::new(
        a.server.shared.clients.clone(),
        service.store.clone(),
        service.manager.clone(),
    );
    let (method, path, body) = if mutating {
        (
            "POST",
            "/api/v1/workspaces",
            Body::from(r#"{"cwd":"/","shell":"/bin/cat"}"#),
        )
    } else {
        ("GET", "/api/v1/state", Body::empty())
    };
    let request = Request::builder()
        .method(method)
        .uri(path)
        .header("host", "machine.invalid")
        .header("content-type", "application/json")
        .body(body)
        .unwrap();
    let observer = relay.http(scope, grant, request).unwrap();
    let open = transport.read().await;
    let Control::Open {
        request_id,
        realm_id,
        kind,
    } = open.control().unwrap()
    else {
        panic!("expected real accepted HTTP stream");
    };
    assert_eq!(realm_id, expected_realm);
    assert_eq!(kind, ChannelKind::Http);
    if !matches!(behavior, ProxyPeer::CloseBefore) {
        let opened = Control::Opened { request_id };
        crate::runtime::bridge::io::write(
            &mut transport.socket,
            &mut transport.encoder,
            opened.kind(),
            open.channel_id(),
            &opened.encode().unwrap(),
        )
        .await
        .unwrap();
        let data = transport.read().await;
        assert_eq!(data.kind(), Kind::Data);
        assert_eq!(data.channel_id(), open.channel_id());
        assert!(
            data.payload()
                .starts_with(format!("{method} {path} HTTP/1.1\r\n").as_bytes())
        );
    }

    let mut transport = Some(transport);
    let unavailable_body = br#"{"error":{"code":"unavailable"}}"#;
    if matches!(behavior, ProxyPeer::ReplyUnavailable) {
        let transport = transport.as_mut().unwrap();
        let mut reply = format!(
            "HTTP/1.1 503 Service Unavailable\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            unavailable_body.len(),
        ).into_bytes();
        reply.extend_from_slice(unavailable_body);
        crate::runtime::bridge::io::write(
            &mut transport.socket,
            &mut transport.encoder,
            Kind::Data,
            open.channel_id(),
            &reply,
        )
        .await
        .unwrap();
    } else {
        drop(transport.take());
    }
    let result = tokio::time::timeout(Duration::from_secs(3), observer)
        .await
        .unwrap()
        .unwrap();
    drop(transport);
    assert!(wire.wait().await.complete);
    assert!(relay.drained().await);
    assert!(scopes.wait().await);
    a.finish().await;
    match (behavior, mutating) {
        (ProxyPeer::CloseBefore, _) => {
            assert!(matches!(
                result,
                Err(Failure::Before(Error::OutcomeUnknown))
            ));
        }
        (ProxyPeer::CloseAfter, _) | (ProxyPeer::ReplyUnavailable, true) => {
            assert!(matches!(result, Err(Failure::Unconfirmed)));
        }
        (ProxyPeer::ReplyUnavailable, false) => {
            let reply = result.expect("confirmed read-only B error");
            assert_eq!(reply.status, 503);
            assert_eq!(reply.body.as_ref(), unavailable_body);
        }
    }
}

#[tokio::test]
async fn proxy_disconnect_after_bytes_is_unconfirmed() {
    proxy_peer_reply(ProxyPeer::CloseAfter, true).await;
}

#[tokio::test]
async fn proxy_disconnect_before_bytes_is_an_admission_failure() {
    proxy_peer_reply(ProxyPeer::CloseBefore, true).await;
}

#[tokio::test]
async fn proxy_mutation_with_ambiguous_peer_503_is_unconfirmed() {
    proxy_peer_reply(ProxyPeer::ReplyUnavailable, true).await;
}

#[tokio::test]
async fn proxy_read_only_with_valid_peer_503_preserves_the_known_status() {
    proxy_peer_reply(ProxyPeer::ReplyUnavailable, false).await;
}

#[tokio::test]
async fn abandoned_browser_upgrade_releases_reservation_without_opening_a_remote_websocket() {
    use crate::runtime::machines::proxy::Relay;

    let a = AgentHttpFixture::new().await;
    let grant = caller(&a);
    let (link, mut wire, mut remote) = raw(id());
    let (registry, scopes) = Registry::new(id(), a.server.shared.clients.clone()).unwrap();
    let epoch = Epoch::new(id()).unwrap();
    let (scope, realm) = tokio::join!(
        registry.open(&grant, &epoch, link.clone()),
        remote.ready(60_000)
    );
    let service = a.server.shared.machines.get().unwrap();
    let relay = Relay::new(
        a.server.shared.clients.clone(),
        service.store.clone(),
        service.manager.clone(),
    );
    let upgrade = relay
        .prepare_websocket(scope.unwrap(), grant, None)
        .unwrap();

    let premature = tokio::time::timeout(Duration::from_millis(40), relay.drained())
        .await
        .is_ok();
    let outbound = tokio::time::timeout(
        Duration::from_millis(40),
        crate::runtime::bridge::io::read(&mut remote.socket, &mut remote.decoder),
    )
    .await;
    drop(upgrade);
    assert!(relay.drained().await);
    let (complete, ()) = tokio::join!(scopes.wait(), remote.acknowledge_close(realm));
    assert!(complete);
    link.stop();
    drop(remote);
    assert!(wire.wait().await.complete);
    a.finish().await;
    assert!(!premature && outbound.is_err());
}

#[tokio::test]
async fn issued_scope_rejects_actual_mux_loss_before_link_notification() {
    let local = AgentHttpFixture::new().await;
    let grant = caller(&local);
    let ((handle, mut wire, mut peer), mux) = raw_with(id(), |stream| Box::new(stream));
    let service = local.server.shared.machines.get().unwrap();
    let epoch = Epoch::new(id()).unwrap();
    let (pin, _) = tokio::join!(
        service.scopes.open(&grant, &epoch, handle.clone()),
        peer.ready(60_000),
    );
    let pin = pin.unwrap();
    assert!(pin.check(&grant).is_ok());

    mux.stop();
    let notification_not_seen = !*handle.closed().borrow();
    let refused = matches!(pin.check(&grant), Err(Error::Closed))
        && matches!(service.scopes.pin(&grant, pin.id()), Err(Error::Closed))
        && matches!(
            service.relay.prepare_websocket(pin, grant, None),
            Err(Error::Closed)
        );
    drop(peer);
    assert!(wire.wait().await.complete);
    local.finish().await;
    assert!(notification_not_seen && refused);
}

struct DataGate {
    socket: tokio::net::UnixStream,
    reached: Option<oneshot::Sender<()>>,
    partial: bool,
    drop_pause: Option<(oneshot::Sender<()>, std::sync::mpsc::Receiver<()>)>,
}

impl Drop for DataGate {
    fn drop(&mut self) {
        if let Some((entered, release)) = self.drop_pause.take() {
            let _ = entered.send(());
            let _ = release.recv_timeout(Duration::from_secs(5));
        }
    }
}

impl tokio::io::AsyncRead for DataGate {
    fn poll_read(
        self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &mut tokio::io::ReadBuf<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::pin::Pin::new(&mut self.get_mut().socket).poll_read(cx, buf)
    }
}
impl tokio::io::AsyncWrite for DataGate {
    fn poll_write(
        self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        bytes: &[u8],
    ) -> std::task::Poll<std::io::Result<usize>> {
        use std::{pin::Pin, task::Poll};
        let own = self.get_mut();
        if own.reached.is_none() && own.partial {
            return Poll::Pending;
        }
        if bytes.starts_with(b"SDB1")
            && bytes.get(4) == Some(&(sodashitsu_machines::wire::Kind::Data as u8))
        {
            if own.reached.is_none() {
                return Poll::Pending;
            }
            let result = if own.partial {
                Pin::new(&mut own.socket).poll_write(cx, &bytes[..1])
            } else {
                Poll::Pending
            };
            if !own.partial || matches!(result, Poll::Ready(Ok(1))) {
                let _ = own.reached.take().unwrap().send(());
            }
            return result;
        }
        Pin::new(&mut own.socket).poll_write(cx, bytes)
    }

    fn poll_flush(
        self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::pin::Pin::new(&mut self.get_mut().socket).poll_flush(cx)
    }
    fn poll_shutdown(
        self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::pin::Pin::new(&mut self.get_mut().socket).poll_shutdown(cx)
    }
}

async fn proxy_cancel_at_first_physical_write(partial: bool) {
    use crate::runtime::machines::proxy::{Failure, Relay};
    use axum::{body::Body, http::Request};
    use sodashitsu_machines::control::Control;

    let local = AgentHttpFixture::new().await;
    let grant = caller(&local);
    let (reached, observed) = oneshot::channel();
    let ((handle, mut wire, mut peer), _) = raw_with(id(), |socket| {
        Box::new(DataGate {
            socket,
            reached: Some(reached),
            partial,
            drop_pause: None,
        })
    });
    let service = local.server.shared.machines.get().unwrap();
    let epoch = Epoch::new(id()).unwrap();
    let (pin, expected_realm) = tokio::join!(
        service.scopes.open(&grant, &epoch, handle),
        peer.ready(60_000),
    );
    let relay = Relay::new(
        local.server.shared.clients.clone(),
        service.store.clone(),
        service.manager.clone(),
    );
    let request = Request::builder()
        .method("POST")
        .uri("/api/v1/workspaces")
        .header("host", "machine.invalid")
        .body(Body::from(r#"{"cwd":"/","shell":"/bin/cat"}"#))
        .unwrap();
    let observer = relay.http(pin.unwrap(), grant, request).unwrap();
    let open = peer.read().await;
    let Control::Open {
        request_id,
        realm_id,
        kind: ChannelKind::Http,
    } = open.control().unwrap()
    else {
        panic!("expected an accepted HTTP channel");
    };
    assert_eq!(realm_id, expected_realm);
    let opened = Control::Opened { request_id };
    crate::runtime::bridge::io::write(
        &mut peer.socket,
        &mut peer.encoder,
        opened.kind(),
        open.channel_id(),
        &opened.encode().unwrap(),
    )
    .await
    .unwrap();
    tokio::time::timeout(Duration::from_secs(2), observed)
        .await
        .unwrap()
        .unwrap();
    relay.stop();
    let result = tokio::time::timeout(Duration::from_secs(2), observer)
        .await
        .unwrap()
        .unwrap();
    let expected = if partial {
        assert!(wire.wait().await.complete);
        let mut physical = Vec::new();
        tokio::time::timeout(
            Duration::from_secs(1),
            peer.socket.read_to_end(&mut physical),
        )
        .await
        .unwrap()
        .unwrap();
        physical == b"S" && matches!(result, Err(Failure::Unconfirmed))
    } else {
        // A cancelled write with no physical progress keeps the same link
        // usable, with no DATA delivered and no gap in its frame sequence.
        let closed_channel = tokio::time::timeout(
            Duration::from_secs(1),
            crate::runtime::bridge::io::read(&mut peer.socket, &mut peer.decoder),
        )
        .await
        .ok()
        .and_then(Result::ok)
        .flatten()
        .is_some_and(|frame| {
            frame.channel_id() == open.channel_id()
                && matches!(frame.control(), Ok(Control::Close { .. }))
        });
        if closed_channel {
            let ack = Control::Closed;
            crate::runtime::bridge::io::write(
                &mut peer.socket,
                &mut peer.encoder,
                ack.kind(),
                open.channel_id(),
                &ack.encode().unwrap(),
            )
            .await
            .unwrap();
            let ping = id();
            peer.send(Control::Ping { id: ping }).await;
            assert!(matches!(peer.read().await.control(), Ok(Control::Pong { id }) if id == ping));
        }
        closed_channel && matches!(result, Err(Failure::Before(_)))
    };
    drop(peer);
    assert!(wire.wait().await.complete);
    assert!(relay.drained().await);
    local.finish().await;
    assert!(expected);
}

#[tokio::test]
async fn selected_data_blocked_before_any_physical_byte_is_before_send() {
    proxy_cancel_at_first_physical_write(false).await;
}

#[tokio::test]
async fn selected_data_with_one_physical_byte_is_unconfirmed() {
    proxy_cancel_at_first_physical_write(true).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn preview_binding_pin_rechecks_expiry_at_the_real_mux_boundary() {
    let a = AgentHttpFixture::new().await;
    let b = AgentHttpFixture::new().await;
    let caller = caller(&a);
    let (socket, controller) = screen(&a, &caller).await;
    let (link, mut wire) = attach(&b).await;
    let scopes = &a.server.shared.machines.get().unwrap().scopes;
    let mut pin = scopes
        .open(&caller, &Epoch::new(id()).unwrap(), link.clone())
        .await
        .unwrap();
    assert_eq!(
        pin.with_controller(&caller, &controller, || true),
        Some(true)
    );

    let original = *pin.entry.phase.borrow();
    let cutoff = Instant::now() + Duration::from_millis(700);
    pin.expires = cutoff;
    pin.entry.phase.send_replace(Phase::Active {
        connection: pin.connection(),
        realm: pin.realm,
        expires: cutoff,
    });
    pin.before_mux = Some(Arc::new(move || {
        assert!(Instant::now() < cutoff);
        while Instant::now() < cutoff {
            std::thread::sleep(cutoff.saturating_duration_since(Instant::now()));
        }
    }));
    let result = pin.with_controller(&caller, &controller, || true);
    pin.entry.phase.send_replace(original);
    assert_eq!(
        result, None,
        "an expired scope reached the publication callback"
    );

    drop(socket);
    link.stop();
    let _ = wire.wait().await;
    a.finish().await;
    b.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn terminal_file_download_relay_uses_remote_scope_and_fixed_length() {
    use serde_json::{Value, json};
    let a = AgentHttpFixture::new().await;
    let b = AgentHttpFixture::with_shell().await;
    std::fs::write(b.root.join("relay-file.txt"), b"remote file contents").unwrap();
    std::fs::write(a.root.join("relay-file.txt"), b"different local data").unwrap();
    let caller = caller(&a);
    let (link, mut wire) = attach(&b).await;
    let service = a.server.shared.machines.get().unwrap();
    let pin = service
        .scopes
        .open(&caller, &Epoch::new(id()).unwrap(), link.clone())
        .await
        .unwrap();
    let socket_url = format!(
        "ws://{}/api/v1/machine-channels/{}/ws/{}",
        a.server.address(),
        pin.id(),
        pin.connection()
    );
    let mut request = socket_url.into_client_request().unwrap();
    request
        .headers_mut()
        .insert("cookie", a.cookie.parse().unwrap());
    request
        .headers_mut()
        .insert("origin", a.server.url().parse().unwrap());
    request
        .headers_mut()
        .insert("sec-websocket-protocol", "soda.v1".parse().unwrap());
    let (mut socket, _) = tokio_tungstenite::connect_async(request).await.unwrap();
    let welcome = tokio::time::timeout(Duration::from_secs(5), socket.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let welcome: Value = serde_json::from_str(welcome.to_text().unwrap()).unwrap();
    let ws = welcome["connection_id"].as_str().unwrap().to_owned();
    let target = json!({"workspace_id":b.workspace,"pane_id":b.pane,"run_id":b.run});
    let candidate = json!({"kind":"path","value":"relay-file.txt"});
    let post = |action: &str, body: Value| {
        a.client
            .post(format!(
                "{}/api/v1/machine-channels/{}/api/v1/terminal-files/{}",
                a.server.url(),
                pin.id(),
                action
            ))
            .header("cookie", &a.cookie)
            .header("soda-machine-connection-id", pin.connection().to_string())
            .header("soda-connection-id", &ws)
            .json(&body)
    };
    let response = post(
        "resolve",
        json!({"target":target,"candidates":[candidate],"files":null}),
    )
    .send()
    .await
    .unwrap();
    assert_eq!(response.status(), 200);
    let resolved: Value = response.json().await.unwrap();
    let response = post("prepare",json!({"target":target,"candidate":candidate,"path":resolved["results"][0]["path"],"revision":resolved["results"][0]["revision"],"purpose":"download","locality":"remote"})).send().await.unwrap();
    assert_eq!(response.status(), 201);
    let action = response.json::<Value>().await.unwrap()["action_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let url = format!(
        "{}/api/v1/machine-channels/{}/terminal-file-download/{}/{}",
        a.server.url(),
        pin.id(),
        pin.connection(),
        action
    );
    for site in ["cross-site", "same-site", "none"] {
        let denied = a
            .client
            .get(&url)
            .header("cookie", &a.cookie)
            .header("sec-fetch-site", site)
            .send()
            .await
            .unwrap();
        assert_eq!(denied.status(), 403, "site={site}");
        let status: Value = post("status", json!({"target":target,"action_id":action}))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(status["state"], "prepared");
    }
    let denied = a
        .client
        .get(&url)
        .header("cookie", &a.cookie)
        .header("sec-fetch-site", "same-origin")
        .header("sec-fetch-site", "same-origin")
        .send()
        .await
        .unwrap();
    assert_eq!(denied.status(), 403);
    let status: Value = post("status", json!({"target":target,"action_id":action}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(status["state"], "prepared");
    let response = a
        .client
        .get(&url)
        .header("cookie", &a.cookie)
        .header("sec-fetch-site", "same-origin")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(response.headers()["content-length"], "20");
    assert_eq!(
        response.headers()["content-type"],
        "application/octet-stream"
    );
    assert!(!response.headers().contains_key("soda-terminal-file-target"));
    assert_eq!(
        response.bytes().await.unwrap().as_ref(),
        b"remote file contents"
    );
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let response = post("status", json!({"target":target,"action_id":action}))
                .send()
                .await
                .unwrap();
            assert_eq!(response.status(), 200);
            let status: Value = response.json().await.unwrap();
            if status["state"] == "sent" && status["transport"]["state"] == "sent" {
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let response = post("prepare",json!({"target":target,"candidate":candidate,"path":resolved["results"][0]["path"],"revision":resolved["results"][0]["revision"],"purpose":"download","locality":"remote"})).send().await.unwrap();
    assert_eq!(response.status(), 201);
    let second = response.json::<Value>().await.unwrap()["action_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let pause = service.terminal_file_download.pause_next_flush();
    let url = format!(
        "{}/api/v1/machine-channels/{}/terminal-file-download/{}/{}",
        a.server.url(),
        pin.id(),
        pin.connection(),
        second
    );
    let response = a
        .client
        .get(url)
        .header("cookie", &a.cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let receiving = tokio::spawn(async move { response.bytes().await });
    tokio::time::timeout(Duration::from_secs(5), pause.entered())
        .await
        .unwrap();
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let response = post("status", json!({"target":target,"action_id":second}))
                .send()
                .await
                .unwrap();
            let status: Value = response.json().await.unwrap();
            if status["state"] == "sent" {
                assert_eq!(status["transport"]["state"], "streaming");
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    assert_eq!(service.terminal_file_download.active_count(), 1);
    let mut wrong_target = target.clone();
    wrong_target["pane_id"] = json!(id());
    let wrong = post("cancel", json!({"target":wrong_target,"action_id":second}))
        .send()
        .await
        .unwrap();
    assert_eq!(wrong.status(), 409);
    let wrong_ws = a
        .client
        .post(format!(
            "{}/api/v1/machine-channels/{}/api/v1/terminal-files/cancel",
            a.server.url(),
            pin.id()
        ))
        .header("cookie", &a.cookie)
        .header("soda-machine-connection-id", pin.connection().to_string())
        .header("soda-connection-id", id().to_string())
        .json(&json!({"target":target,"action_id":second}))
        .send()
        .await
        .unwrap();
    assert_eq!(wrong_ws.status(), 409);
    assert_eq!(service.terminal_file_download.active_count(), 1);
    let result = post("cancel", json!({"target":target,"action_id":second}))
        .send()
        .await
        .unwrap();
    assert_eq!(result.status(), 200);
    let result: Value = result.json().await.unwrap();
    assert_eq!(result["state"], "sent");
    assert_eq!(result["transport"]["state"], "interrupted");
    pause.release();
    let _ = receiving.await;
    tokio::time::timeout(Duration::from_secs(5), async {
        while service.terminal_file_download.active_count() != 0 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let status = post("status", json!({"target":target,"action_id":second}))
        .send()
        .await
        .unwrap();
    let status: Value = status.json().await.unwrap();
    assert_eq!(status["state"], "sent");
    assert_eq!(status["transport"]["state"], "interrupted");
    socket.close(None).await.unwrap();
    link.stop();
    assert!(wire.wait().await.complete);
    a.finish().await;
    b.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn terminal_file_absent_capability_does_not_open_a_channel() {
    let a = AgentHttpFixture::new().await;
    let grant = caller(&a);
    let (link, mut wire, mut remote) = raw(id());
    let service = a.server.shared.machines.get().unwrap();
    let epoch = Epoch::new(id()).unwrap();
    let (pin, _) = tokio::join!(
        service.scopes.open(&grant, &epoch, link.clone()),
        remote.ready(60_000)
    );
    let pin = pin.unwrap();
    let url = format!(
        "{}/api/v1/machine-channels/{}/terminal-file-download/{}/{}",
        a.server.url(),
        pin.id(),
        pin.connection(),
        id()
    );
    let response = a
        .client
        .get(url)
        .header("cookie", &a.cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 503);
    assert!(
        tokio::time::timeout(
            Duration::from_millis(100),
            crate::runtime::bridge::io::read(&mut remote.socket, &mut remote.decoder)
        )
        .await
        .is_err()
    );
    link.stop();
    drop(remote);
    assert!(wire.wait().await.complete);
    a.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn terminal_file_cross_site_requests_do_not_open_mux_channel() {
    let a = AgentHttpFixture::new().await;
    let grant = caller(&a);
    let ((link, mut wire, mut remote), _) = raw_with_capabilities(
        id(),
        vec![
            "workspace-v1".into(),
            "terminal-v1".into(),
            "terminal-file-download-v1".into(),
        ],
        |stream| Box::new(stream),
    );
    let service = a.server.shared.machines.get().unwrap();
    let epoch = Epoch::new(id()).unwrap();
    let (pin, _) = tokio::join!(
        service.scopes.open(&grant, &epoch, link.clone()),
        remote.ready(60_000)
    );
    let pin = pin.unwrap();
    let url = format!(
        "{}/api/v1/machine-channels/{}/terminal-file-download/{}/{}",
        a.server.url(),
        pin.id(),
        pin.connection(),
        id()
    );
    for site in ["cross-site", "same-site", "none"] {
        let response = a
            .client
            .get(&url)
            .header("cookie", &a.cookie)
            .header("sec-fetch-site", site)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 403);
    }
    let response = a
        .client
        .get(&url)
        .header("cookie", &a.cookie)
        .header("sec-fetch-site", "same-origin")
        .header("sec-fetch-site", "same-origin")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 403);
    assert!(
        tokio::time::timeout(
            Duration::from_millis(100),
            crate::runtime::bridge::io::read(&mut remote.socket, &mut remote.decoder)
        )
        .await
        .is_err()
    );
    link.stop();
    drop(remote);
    assert!(wire.wait().await.complete);
    a.finish().await;
}

#[tokio::test]
async fn git_relay_observer_drop_reclaims_opening_and_active_channels() {
    use crate::runtime::machines::proxy::Relay;
    use axum::{body::Body, http::Request};
    use sodashitsu_machines::{control::Control, wire::Kind};
    for active in [false, true] {
        let a = AgentHttpFixture::new().await;
        let grant = caller(&a);
        let (link, mut wire, mut remote) = raw(id());
        let (registry, scopes) = Registry::new(id(), a.server.shared.clients.clone()).unwrap();
        let epoch = Epoch::new(id()).unwrap();
        let (scope, realm) = tokio::join!(
            registry.open(&grant, &epoch, link.clone()),
            remote.ready(60_000)
        );
        let service = a.server.shared.machines.get().unwrap();
        let relay = Relay::new(
            a.server.shared.clients.clone(),
            service.store.clone(),
            service.manager.clone(),
        );
        let request = Request::builder()
            .method("POST")
            .uri("/api/v1/files/git-history")
            .header("host", "machine.invalid")
            .header("content-type", "application/json")
            .body(Body::from(format!(
                r#"{{"workspace_id":"{}"}}"#,
                a.workspace
            )))
            .unwrap();
        let mut observer = Some(relay.http(scope.unwrap(), grant, request).unwrap());
        let open = remote.read().await;
        let Control::Open { request_id, .. } = open.control().unwrap() else {
            panic!("expected OPEN")
        };
        if !active {
            drop(observer.take());
        }
        let opened = Control::Opened { request_id };
        crate::runtime::bridge::io::write(
            &mut remote.socket,
            &mut remote.encoder,
            opened.kind(),
            open.channel_id(),
            &opened.encode().unwrap(),
        )
        .await
        .unwrap();
        if active {
            let data = remote.read().await;
            assert_eq!(data.kind(), Kind::Data);
            drop(observer.take());
        }
        loop {
            let frame = remote.read().await;
            assert_ne!(frame.kind(), Kind::Data, "cancelled opening sent data");
            if frame.channel_id() == open.channel_id()
                && matches!(frame.control(), Ok(Control::Close { .. }))
            {
                let closed = Control::Closed;
                crate::runtime::bridge::io::write(
                    &mut remote.socket,
                    &mut remote.encoder,
                    closed.kind(),
                    frame.channel_id(),
                    &closed.encode().unwrap(),
                )
                .await
                .unwrap();
                break;
            }
        }
        assert!(
            tokio::time::timeout(Duration::from_secs(3), relay.drained())
                .await
                .unwrap()
        );
        let (done, ()) = tokio::join!(scopes.wait(), remote.acknowledge_close(realm));
        assert!(done);
        link.stop();
        drop(remote);
        assert!(wire.wait().await.complete);
        a.finish().await;
    }
}

#[tokio::test]
async fn git_relay_reads_four_paths_over_actual_bridge() {
    use axum::{body::Body, http::Request};
    use serde_json::json;
    let a = AgentHttpFixture::new().await;
    let b = AgentHttpFixture::with_project().await;
    let grant = caller(&a);
    let (link, mut wire) = attach(&b).await;
    let service = a.server.shared.machines.get().unwrap();
    let pin = service
        .scopes
        .open(&grant, &Epoch::new(id()).unwrap(), link.clone())
        .await
        .unwrap();
    assert!(
        pin.capabilities()
            .iter()
            .any(|value| value == "git-read-v1")
    );
    for (path, body) in [
        (
            "/api/v1/files/git-history",
            json!({"workspace_id":b.workspace}),
        ),
        (
            "/api/v1/files/git-status",
            json!({"workspace_id":b.workspace}),
        ),
        (
            "/api/v1/files/git-commit-diff",
            json!({"workspace_id":b.workspace,"commit_id":"a".repeat(40),"path":null}),
        ),
        (
            "/api/v1/files/git-worktree-diff",
            json!({"workspace_id":b.workspace,"mode":"unstaged","path":null}),
        ),
    ] {
        let request = Request::builder()
            .method("POST")
            .uri(path)
            .header("host", "machine.invalid")
            .header("content-type", "application/json")
            .header("connection", "close")
            .body(Body::from(body.to_string()))
            .unwrap();
        let reply = service
            .relay
            .http(pin.clone(), grant.clone(), request)
            .unwrap()
            .await
            .unwrap()
            .unwrap();
        assert_eq!(reply.status, 200, "{path}");
        assert!(
            std::str::from_utf8(&reply.body)
                .unwrap()
                .contains("not_repository")
        );
    }
    assert!(service.relay.drained().await);
    link.stop();
    assert!(wire.wait().await.complete);
    b.finish().await;
    a.finish().await;
}

#[tokio::test]
async fn git_http_preflight_rejects_missing_capability_before_body_or_open() {
    let a = AgentHttpFixture::new().await;
    let grant = caller(&a);
    let (link, mut wire, mut remote) = raw(id());
    let service = a.server.shared.machines.get().unwrap();
    let epoch = Epoch::new(id()).unwrap();
    let (pin, realm) = tokio::join!(
        service.scopes.open(&grant, &epoch, link.clone()),
        remote.ready(60_000)
    );
    let pin = pin.unwrap();
    let response = a
        .client
        .post(format!(
            "{}/api/v1/machine-channels/{}/api/v1/files/git-history",
            a.server.url(),
            pin.id()
        ))
        .header("cookie", &a.cookie)
        .header("soda-machine-connection-id", pin.connection().to_string())
        .header("content-type", "application/json")
        .body("x".repeat(1025))
        .send()
        .await
        .unwrap();
    assert_ne!(response.status(), reqwest::StatusCode::PAYLOAD_TOO_LARGE);
    assert!(!response.status().is_success());
    assert!(
        tokio::time::timeout(
            Duration::from_millis(100),
            crate::runtime::bridge::io::read(&mut remote.socket, &mut remote.decoder)
        )
        .await
        .is_err()
    );
    drop(pin);
    let ((), ()) = tokio::join!(
        service.scopes.retire_epoch(&epoch),
        remote.acknowledge_close(realm)
    );
    link.stop();
    drop(remote);
    assert!(wire.wait().await.complete);
    a.finish().await;
}

#[tokio::test]
async fn git_relay_dropped_observer_before_dispatch_never_opens() {
    use crate::runtime::machines::proxy::Relay;
    use axum::{body::Body, http::Request};
    let a = AgentHttpFixture::new().await;
    let grant = caller(&a);
    let (link, mut wire, mut remote) = raw(id());
    let (registry, scopes) = Registry::new(id(), a.server.shared.clients.clone()).unwrap();
    let epoch = Epoch::new(id()).unwrap();
    let (scope, realm) = tokio::join!(
        registry.open(&grant, &epoch, link.clone()),
        remote.ready(60_000)
    );
    let service = a.server.shared.machines.get().unwrap();
    let relay = Relay::new(
        a.server.shared.clients.clone(),
        service.store.clone(),
        service.manager.clone(),
    );
    let (entered, resume) = relay.pause_next_before_open_poll();
    let request = Request::builder()
        .method("POST")
        .uri("/api/v1/files/git-history")
        .body(Body::from("{}"))
        .unwrap();
    let observer = relay.http(scope.unwrap(), grant, request).unwrap();
    tokio::time::timeout(Duration::from_secs(2), entered)
        .await
        .unwrap()
        .unwrap();
    drop(observer);
    resume.send(()).unwrap();
    let opened = tokio::time::timeout(
        Duration::from_millis(200),
        crate::runtime::bridge::io::read(&mut remote.socket, &mut remote.decoder),
    )
    .await;
    let saw_open = opened.is_ok();
    if let Ok(Ok(Some(frame))) = opened {
        use sodashitsu_machines::control::Control;
        let Control::Open { request_id, .. } = frame.control().unwrap() else {
            panic!("expected OPEN")
        };
        let reply = Control::Opened { request_id };
        crate::runtime::bridge::io::write(
            &mut remote.socket,
            &mut remote.encoder,
            reply.kind(),
            frame.channel_id(),
            &reply.encode().unwrap(),
        )
        .await
        .unwrap();
        let close = remote.read().await;
        assert!(matches!(close.control(), Ok(Control::Close { .. })));
        let closed = Control::Closed;
        crate::runtime::bridge::io::write(
            &mut remote.socket,
            &mut remote.encoder,
            closed.kind(),
            close.channel_id(),
            &closed.encode().unwrap(),
        )
        .await
        .unwrap();
    }
    assert!(
        tokio::time::timeout(Duration::from_secs(2), relay.drained())
            .await
            .unwrap()
    );
    let (complete, ()) = tokio::join!(scopes.wait(), remote.acknowledge_close(realm));
    assert!(complete);
    link.stop();
    drop(remote);
    assert!(wire.wait().await.complete);
    a.finish().await;
    assert!(!saw_open, "observer drop before first poll emitted OPEN");
}
