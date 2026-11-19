use super::*;
use crate::runtime::{Server, http::AgentHttpFixture};
use futures_util::StreamExt;
use reqwest::StatusCode;
use serde_json::{Value, json};
use sodashitsu_domain::{SessionDocument, new_id};
use sodashitsu_tasks::operator::REPLY_BYTES;
use std::{fs, time::Duration};
use tokio::net::TcpStream;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, tungstenite::client::IntoClientRequest};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;
const WAIT: Duration = Duration::from_secs(4);

async fn login(f: &AgentHttpFixture) -> String {
    let response = f
        .client
        .post(format!("{}/api/v1/login", f.server.url()))
        .json(&json!({"token": f.token.expose()}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    response.headers()["set-cookie"]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .into()
}

async fn socket(f: &AgentHttpFixture, cookie: &str) -> (Socket, String) {
    let mut request = format!("ws://{}/api/v1/ws", f.server.address())
        .into_client_request()
        .unwrap();
    for (name, value) in [
        ("cookie", cookie),
        ("origin", &f.server.url()),
        ("sec-websocket-protocol", "soda.v1"),
    ] {
        request.headers_mut().insert(name, value.parse().unwrap());
    }
    let (mut socket, _) = tokio_tungstenite::connect_async(request).await.unwrap();
    let message = tokio::time::timeout(WAIT, socket.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let welcome: Value = serde_json::from_str(message.to_text().unwrap()).unwrap();
    assert_eq!(welcome["event"], "welcome");
    (socket, welcome["connection_id"].as_str().unwrap().into())
}

fn post(
    f: &AgentHttpFixture,
    cookie: Option<&str>,
    connection: Option<&str>,
) -> reqwest::RequestBuilder {
    let mut request = f.client.post(format!("{}{PATH}", f.server.url()));
    if let Some(cookie) = cookie {
        request = request.header("cookie", cookie);
    }
    if let Some(connection) = connection {
        request = request.header("soda-connection-id", connection);
    }
    request
}

async fn result(request: reqwest::RequestBuilder, body: &Value, expected: StatusCode) -> Value {
    let response = request.json(body).send().await.unwrap();
    assert_eq!(response.status(), expected);
    assert_eq!(response.headers()["cache-control"], "no-store");
    let bytes = response.bytes().await.unwrap();
    assert!(bytes.len() <= REPLY_BYTES);
    serde_json::from_slice(&bytes).unwrap()
}

fn assign_project(f: &AgentHttpFixture) {
    let source = f.server.shared.panes.source();
    let expected = source.current().unwrap();
    let mut snapshot = expected.snapshot().clone();
    snapshot.workspaces[0].project_dir = Some(f.root.to_str().unwrap().into());
    source
        .publish_fixture(
            &expected,
            Arc::new(SessionDocument::new(snapshot).unwrap()),
            &f.server.shared.clients,
        )
        .unwrap();
}

fn create(f: &AgentHttpFixture) -> Value {
    json!({
        "action":"create", "operation_id":new_id().unwrap(), "workspace_id":f.workspace,
        "pane_id":f.pane, "run_id":f.run, "kind":"codex",
    })
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_http_two_websockets_claim_once_and_only_the_winner_can_finish() {
    let f = AgentHttpFixture::new().await;
    assign_project(&f);
    let other_cookie = login(&f).await;
    let (mut first, first_id) = socket(&f, &f.cookie).await;
    let (mut second, second_id) = socket(&f, &other_cookie).await;
    let original_state = fs::read(f.config.state_dir.join("session.json")).unwrap();
    let create = create(&f);
    let list = json!({"action":"list","workspace_id":f.workspace});

    assert_eq!(
        result(post(&f, None, None), &list, StatusCode::UNAUTHORIZED).await,
        json!({"error":{"code":"authentication_required"}})
    );
    let pending = result(post(&f, Some(&f.cookie), None), &create, StatusCode::OK).await;
    assert_eq!(pending["request"]["state"], "pending");
    assert!(pending.get("claim").is_none());
    let listed = result(post(&f, Some(&other_cookie), None), &list, StatusCode::OK).await;
    assert_eq!(listed["requests"], json!([pending["request"]]));

    let request = &pending["request"]["request_id"];
    let claim = json!({"action":"claim","request_id":request});
    assert_eq!(
        result(
            post(&f, Some(&f.cookie), Some(&second_id)),
            &claim,
            StatusCode::UNAUTHORIZED
        )
        .await,
        json!({"error":{"code":"authentication_required"}})
    );
    let request_one = post(&f, Some(&f.cookie), Some(&first_id))
        .json(&claim)
        .send();
    let request_two = post(&f, Some(&other_cookie), Some(&second_id))
        .json(&claim)
        .send();
    let (one, two) = tokio::join!(request_one, request_two);
    let (one, two) = (one.unwrap(), two.unwrap());
    let (response, winner, loser) = match (one.status(), two.status()) {
        (StatusCode::OK, StatusCode::CONFLICT) => {
            (one, (&f.cookie, &first_id), (&other_cookie, &second_id))
        }
        (StatusCode::CONFLICT, StatusCode::OK) => {
            (two, (&other_cookie, &second_id), (&f.cookie, &first_id))
        }
        statuses => panic!("expected one claim, observed {statuses:?}"),
    };
    assert_eq!(response.headers()["cache-control"], "no-store");
    let response: Value = response.json().await.unwrap();
    assert_eq!(response["request"]["state"], "claimed");
    let secret = response["claim"].as_str().unwrap();
    assert_eq!(secret.len(), 64);
    let finish = json!({"action":"finish","request_id":request,"claim":secret,"result":"launched"});
    assert_eq!(
        result(
            post(&f, Some(loser.0), Some(loser.1)),
            &finish,
            StatusCode::NOT_FOUND
        )
        .await,
        json!({"error":{"code":"work_not_found"}})
    );
    assert_eq!(
        result(
            post(&f, Some(winner.0), Some(winner.1)),
            &claim,
            StatusCode::CONFLICT
        )
        .await,
        json!({"error":{"code":"work_changed"}})
    );
    let done = result(
        post(&f, Some(winner.0), Some(winner.1)),
        &finish,
        StatusCode::OK,
    )
    .await;
    assert_eq!(done["request"]["state"], "launched");
    assert!(!done.to_string().contains(secret));
    let listed = result(post(&f, Some(&f.cookie), None), &list, StatusCode::OK).await;
    assert_eq!(listed["requests"], json!([done["request"]]));
    assert!(!listed.to_string().contains(secret));
    assert_eq!(
        fs::read(f.config.state_dir.join("session.json")).unwrap(),
        original_state
    );
    let pane: Value = f
        .client
        .get(format!("{}/api/v1/panes/{}/status", f.server.url(), f.pane))
        .header("cookie", &f.cookie)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(pane["run_id"], f.run.to_string());
    first.close(None).await.unwrap();
    second.close(None).await.unwrap();
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_http_rejects_disconnected_screen_and_does_not_persist_the_ledger() {
    let f = AgentHttpFixture::new().await;
    assign_project(&f);
    let (mut original, connection) = socket(&f, &f.cookie).await;
    let pending = result(post(&f, Some(&f.cookie), None), &create(&f), StatusCode::OK).await;
    let claim = json!({"action":"claim","request_id":pending["request"]["request_id"]});
    let claimed = result(
        post(&f, Some(&f.cookie), Some(&connection)),
        &claim,
        StatusCode::OK,
    )
    .await;
    original.close(None).await.unwrap();
    drop(original);
    tokio::time::timeout(WAIT, async {
        while f.server.shared.clients.is_live_connection(&connection) {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    let (mut other, other_id) = socket(&f, &f.cookie).await;
    let finish = json!({"action":"finish","request_id":pending["request"]["request_id"],
        "claim":claimed["claim"],"result":"failed"});
    assert_eq!(
        result(
            post(&f, Some(&f.cookie), Some(&connection)),
            &finish,
            StatusCode::UNAUTHORIZED
        )
        .await,
        json!({"error":{"code":"authentication_required"}})
    );
    assert_eq!(
        result(
            post(&f, Some(&f.cookie), Some(&other_id)),
            &finish,
            StatusCode::NOT_FOUND
        )
        .await,
        json!({"error":{"code":"work_not_found"}})
    );
    assert_eq!(
        result(
            post(&f, Some(&f.cookie), Some(&other_id)),
            &claim,
            StatusCode::CONFLICT
        )
        .await,
        json!({"error":{"code":"work_changed"}})
    );

    other.close(None).await.unwrap();
    let oversized = post(&f, Some(&f.cookie), None)
        .header("content-type", "application/json")
        .body(" ".repeat(MAX_BODY_BYTES + 1))
        .send()
        .await
        .unwrap();
    assert_eq!(oversized.status(), StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(oversized.headers()["cache-control"], "no-store");
    let config = f.config.clone();
    let list = json!({"action":"list","workspace_id":f.workspace});
    assert!(f.server.shutdown().await.unwrap().complete);
    let mut restarted = Server::start(config).await.unwrap();
    assert!(restarted.take_initial_token().is_none());
    let listed = f
        .client
        .post(format!("{}{PATH}", restarted.url()))
        .header("cookie", &f.cookie)
        .json(&list)
        .send()
        .await
        .unwrap();
    assert_eq!(listed.status(), StatusCode::OK);
    assert_eq!(listed.json::<Value>().await.unwrap()["requests"], json!([]));
    assert!(restarted.shutdown().await.unwrap().complete);
    fs::remove_dir_all(f.root).unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_http_claim_cancels_its_worker_when_the_associated_websocket_disconnects() {
    let f = AgentHttpFixture::new().await;
    assign_project(&f);
    let (mut ws, connection) = socket(&f, &f.cookie).await;
    let pending = result(post(&f, Some(&f.cookie), None), &create(&f), StatusCode::OK).await;
    let request = json!({"action":"claim","request_id":pending["request"]["request_id"]});
    let broker = &f.server.shared.operator_requests;
    let gate = broker.gate_project();
    let claimed = tokio::spawn(
        post(&f, Some(&f.cookie), Some(&connection))
            .json(&request)
            .send(),
    );
    let quick = Duration::from_secs(2);
    tokio::time::timeout(quick, gate.entered.notified())
        .await
        .unwrap();
    ws.close(None).await.unwrap();
    drop(ws);
    let response = tokio::time::timeout(quick, claimed)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    tokio::time::timeout(quick, gate.exited.notified())
        .await
        .unwrap();
    tokio::time::timeout(quick, broker.wait_for_project_capacity())
        .await
        .unwrap();

    let (mut another, connection) = socket(&f, &f.cookie).await;
    let next = result(
        post(&f, Some(&f.cookie), Some(&connection)),
        &request,
        StatusCode::OK,
    )
    .await;
    assert_eq!(next["request"]["state"], "claimed");
    another.close(None).await.unwrap();
    f.finish().await;
}

mod launch;
