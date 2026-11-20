use super::{Fixture, Role, id};
use crate::runtime::{bridge::dispatch, http, transport};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use sodashitsu_agent_usage::Sources;
use std::{fs, os::unix::fs::PermissionsExt, time::Duration};
use tokio::{net::UnixStream, time::timeout};
use tokio_tungstenite::{
    WebSocketStream,
    tungstenite::{Message, client::IntoClientRequest},
};

const WAIT: Duration = Duration::from_secs(4);
const SESSION: &str = "direct-b-history";

async fn value(socket: &mut WebSocketStream<UnixStream>) -> Value {
    let frame = timeout(WAIT, socket.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    serde_json::from_str(frame.to_text().unwrap()).unwrap()
}

#[tokio::test]
async fn history_b_detach_rejects_the_prepared_list() {
    detached_b(true).await;
}

#[tokio::test]
async fn history_b_detach_rejects_the_prepared_resume_even_if_the_reply_is_also_fenced() {
    detached_b(false).await;
}

async fn detached_b(list: bool) {
    let fixture = Fixture::new().await;
    let f = &fixture.f;
    let shared = fixture.shared();
    let peer = fixture.peer().await;
    let link = id();
    let realm = fixture
        .realms
        .open(&peer.proof, link, Role::TerminalClient)
        .unwrap();
    let actor = fixture.realms.actor(link, realm.realm_id).unwrap();
    let secret = actor.secret().unwrap();
    let home = f.root.join("history-home");
    let directory = home.join(".claude/projects/fixture");
    fs::create_dir_all(&directory).unwrap();
    fs::write(
        directory.join(format!("{SESSION}.jsonl")),
        b"{\"message\":{\"role\":\"user\",\"content\":\"Only B's history\"}}\n",
    )
    .unwrap();
    shared
        .agent_usage
        .fixture_sources(Sources::new(Some(home), None, None));
    let bin = f.root.join("history-bin");
    fs::create_dir(&bin).unwrap();
    let marker = f.root.join("would-resume");
    let engine = bin.join("claude");
    fs::write(
        &engine,
        format!(
            "#!/bin/sh\n/bin/touch {:?}\nexec /bin/cat\n",
            marker.to_str().unwrap()
        ),
    )
    .unwrap();
    fs::set_permissions(engine, fs::Permissions::from_mode(0o755)).unwrap();
    shared
        .operator_requests
        .set_launch_path_for_test(bin.into_os_string());

    // B's real HTTP/WebSocket flow continues to run after physical detach;
    // neither A nor a dropped B transport can hide a missing final guard.
    let (server, client) = UnixStream::pair().unwrap();
    let view = dispatch::view(&shared, actor);
    let router = http::router(view.clone());
    let connection = tokio::spawn(transport::serve(server, view, router, true));
    let mut upgrade = format!("ws://{}/api/v1/ws", f.server.address())
        .into_client_request()
        .unwrap();
    upgrade
        .headers_mut()
        .insert("sec-websocket-protocol", "soda.v1".parse().unwrap());
    let (mut socket, response) = tokio_tungstenite::client_async(upgrade, client)
        .await
        .unwrap();
    assert_eq!(response.status(), 101);
    let welcome = value(&mut socket).await;
    assert_eq!(welcome["event"], "welcome");
    let client_id = welcome["connection_id"].as_str().unwrap();

    let request = if list {
        json!({"id":1,"method":"agent_sessions"})
    } else {
        json!({"id":1,"method":"agent_resume","params":{
            "workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run,
            "kind":"claude","session_id":SESSION,
        }})
    };
    let list_gate = list.then(|| shared.agent_usage.publication_fixture());
    let resume_gate = (!list).then(|| shared.operator_requests.pause_resume_commit_for_test());
    socket
        .send(Message::Text(request.to_string().into()))
        .await
        .unwrap();
    if let Some(gate) = &list_gate {
        timeout(WAIT, gate.ready.notified()).await.unwrap();
    }
    let release_resume = if let Some((ready, release)) = resume_gate {
        timeout(WAIT, ready).await.unwrap().unwrap();
        let document = shared.panes.current().unwrap();
        assert_eq!(document.snapshot().workspaces[0].tabs.len(), 2);
        Some(release)
    } else {
        None
    };
    peer.lifetime.close();
    assert!(!peer.proof.current());
    assert!(shared.auth.verify_session(Some(&secret)));
    assert!(shared.clients.is_live_connection(client_id));
    if let Some(gate) = list_gate {
        gate.resume.notify_one();
    }
    if let Some(release) = release_resume {
        release.send(()).unwrap();
    }
    let reply = timeout(WAIT, async {
        loop {
            let message = value(&mut socket).await;
            if message["id"] == 1 {
                break message;
            }
        }
    })
    .await
    .unwrap();
    assert_eq!(reply["error"]["code"], "authentication_required", "{reply}");
    assert!(reply.get("result").is_none());
    assert!(!marker.exists());
    if !list {
        let current = shared.panes.current().unwrap();
        let added = current.snapshot().workspaces[0].tabs[1].panes[0].id;
        let status: Value = f
            .client
            .get(format!("{}/api/v1/panes/{added}/status", f.server.url()))
            .header("cookie", &f.cookie)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(status["run_id"].is_null());
    }
    drop(socket);
    timeout(WAIT, connection).await.unwrap().unwrap();
    fixture.realms.close(link, realm.realm_id).unwrap();
    fixture.finish().await;
}
