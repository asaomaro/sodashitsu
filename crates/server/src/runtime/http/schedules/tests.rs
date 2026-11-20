use super::*;
use crate::runtime::http::AgentHttpFixture;
use futures_util::{SinkExt, StreamExt};
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio_tungstenite::{
    connect_async,
    tungstenite::{Message, client::IntoClientRequest},
};

fn draft(workspace: uuid::Uuid) -> Value {
    json!({
        "label":"check", "enabled":false, "trigger":{"kind":"once","at_ms":0},
        "action":{"kind":"command","workspace_id":workspace,"command":"true"},
        "timeout_seconds":5,
    })
}

fn post(fixture: &AgentHttpFixture, path: &str) -> reqwest::RequestBuilder {
    fixture
        .client
        .post(format!("{}{path}", fixture.server.url()))
        .header("cookie", &fixture.cookie)
}

#[tokio::test]
async fn schedule_authentication_rejects_unread_body_and_revoked_session() {
    let fixture = AgentHttpFixture::with_project().await;
    let address = fixture.server.address;
    let mut socket = tokio::net::TcpStream::connect(address).await.unwrap();
    let request = format!(
        "POST {PATH} HTTP/1.1\r\nHost: {address}\r\nContent-Type: application/json\r\nContent-Length: 100000\r\nConnection: close\r\n\r\n"
    );
    socket.write_all(request.as_bytes()).await.unwrap();
    let mut response = Vec::new();
    tokio::time::timeout(Duration::from_secs(1), socket.read_to_end(&mut response))
        .await
        .unwrap()
        .unwrap();
    assert!(
        response.starts_with(b"HTTP/1.1 401 "),
        "{}",
        String::from_utf8_lossy(&response)
    );

    let logout = post(&fixture, "/api/v1/logout").send().await.unwrap();
    assert!(logout.status().is_success());
    let result = post(&fixture, PATH)
        .json(&draft(fixture.workspace))
        .send()
        .await
        .unwrap();
    assert_eq!(result.status(), StatusCode::UNAUTHORIZED);
    assert!(
        fixture
            .server
            .shared
            .schedules
            .snapshot()
            .jobs()
            .next()
            .is_none()
    );
    fixture.finish().await;
}

#[tokio::test]
async fn schedule_current_rest_and_opt_in_socket_share_only_committed_revision() {
    let fixture = AgentHttpFixture::with_project().await;
    let base = fixture.server.url();
    let uri = format!("{}/api/v1/ws", base.replacen("http", "ws", 1));
    let handshake = || {
        let mut request = uri.as_str().into_client_request().unwrap();
        request
            .headers_mut()
            .insert("cookie", fixture.cookie.parse().unwrap());
        request
            .headers_mut()
            .insert("sec-websocket-protocol", "soda.v1".parse().unwrap());
        request
    };
    let (mut subscribed, _) = connect_async(handshake()).await.unwrap();
    let (mut ordinary, _) = connect_async(handshake()).await.unwrap();
    for socket in [&mut subscribed, &mut ordinary] {
        let data = socket.next().await.unwrap().unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(data.to_text().unwrap()).unwrap()["event"],
            "welcome"
        );
    }
    subscribed
        .send(Message::Text(
            json!({"id":1,"method":"schedules_subscribe"})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
    let first = subscribed.next().await.unwrap().unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(first.to_text().unwrap()).unwrap(),
        json!({"id":1,"result":{"revision":0}})
    );

    let valid = draft(fixture.workspace);
    let mut malformed = valid.clone();
    malformed["typo"] = json!(true);
    assert_eq!(
        post(&fixture, PATH)
            .json(&malformed)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        post(&fixture, PATH)
            .json(&draft(uuid::Uuid::new_v4()))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        post(&fixture, PATH)
            .header("content-type", "application/json")
            .body(vec![b' '; MAX_DRAFT_BYTES + 1])
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::PAYLOAD_TOO_LARGE
    );

    let saved = post(&fixture, PATH).json(&valid).send().await.unwrap();
    assert_eq!(saved.status(), StatusCode::CREATED);
    let saved: Value = saved.json().await.unwrap();
    let update = subscribed.next().await.unwrap().unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(update.to_text().unwrap()).unwrap(),
        json!({"event":"schedules_changed","revision":saved["revision"]})
    );
    let listed: Value = fixture
        .client
        .get(format!("{base}{PATH}"))
        .header("cookie", &fixture.cookie)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(listed["revision"], saved["revision"]);
    assert_eq!(listed["jobs"][0]["id"], saved["id"]);

    ordinary
        .send(Message::Text(
            json!({"id":1,"method":"ping"}).to_string().into(),
        ))
        .await
        .unwrap();
    let pong = ordinary.next().await.unwrap().unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(pong.to_text().unwrap()).unwrap(),
        json!({"id":1,"result":{"pong":true}})
    );

    let job = saved["id"].as_str().unwrap();
    let accepted = post(&fixture, &format!("{PATH}/{job}/run"))
        .send()
        .await
        .unwrap();
    assert_eq!(accepted.status(), StatusCode::ACCEPTED);
    let receipt: Value = accepted.json().await.unwrap();
    let deletion = fixture
        .client
        .delete(format!("{base}{PATH}/{job}"))
        .header("cookie", &fixture.cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(deletion.status(), StatusCode::OK);
    let read_after: Value = fixture
        .client
        .get(format!("{base}{PATH}"))
        .header("cookie", &fixture.cookie)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(read_after["jobs"], json!([]));
    assert_eq!(read_after["runs"][0]["id"], receipt["id"]);
    assert_eq!(read_after["runs"][0]["job_id"], job);
    drop((ordinary, subscribed));
    fixture.finish().await;
}
