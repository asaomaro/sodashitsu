use super::{ChannelKind, Connection, Fixture, Role};
use crate::runtime::http::AgentHttpFixture;
use serde_json::{Value, json};
use sodashitsu_machines::control::TERMINAL_FILE_DOWNLOAD_CAPABILITY;
use uuid::Uuid;

fn post(action: &str, connection: Uuid, payload: Value) -> String {
    let body = payload.to_string();
    format!(
        "POST /api/v1/terminal-files/{action} HTTP/1.1\r\nHost: machine.invalid\r\nConnection: close\r\nContent-Type: application/json\r\nSoda-Connection-Id: {connection}\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )
}
fn status(bytes: &[u8]) -> u16 {
    std::str::from_utf8(bytes)
        .unwrap()
        .lines()
        .next()
        .unwrap()
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse()
        .unwrap()
}
fn body(bytes: &[u8]) -> &[u8] {
    let end = bytes.windows(4).position(|p| p == b"\r\n\r\n").unwrap() + 4;
    &bytes[end..]
}
async fn prepare(
    c: &mut Connection,
    realm: Uuid,
    ws: Uuid,
    target: Value,
    candidate: Value,
) -> String {
    let resolve = post(
        "resolve",
        ws,
        json!({"target":target,"candidates":[candidate],"files":null}),
    );
    let response = c.http(realm, &resolve).await;
    assert_eq!(
        status(&response),
        200,
        "{}",
        String::from_utf8_lossy(&response)
    );
    let result: Value = serde_json::from_slice(body(&response)).unwrap();
    assert_eq!(result["results"][0]["kind"], "file", "{result}");
    let request = post(
        "prepare",
        ws,
        json!({"target":target,"candidate":candidate,"path":result["results"][0]["path"],"revision":result["results"][0]["revision"],"purpose":"download","locality":"remote"}),
    );
    let response = c.http(realm, &request).await;
    assert_eq!(
        status(&response),
        201,
        "{}",
        String::from_utf8_lossy(&response)
    );
    serde_json::from_slice::<Value>(body(&response)).unwrap()["action_id"]
        .as_str()
        .unwrap()
        .to_owned()
}
fn get(method: &str, id: &str, extra: &str) -> String {
    format!(
        "{method} /api/v1/terminal-files/download/{id} HTTP/1.1\r\nHost: machine.invalid\r\nConnection: close\r\n{extra}\r\n"
    )
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn dedicated_download_is_bound_to_actor_and_one_use() {
    let f = Fixture::from_http(AgentHttpFixture::with_shell().await).await;
    let data = b"terminal file from the remote actor";
    std::fs::write(f.f.root.join("download.txt"), data).unwrap();
    let target = json!({"workspace_id":f.f.workspace,"pane_id":f.f.pane,"run_id":f.f.run});
    let candidate = json!({"kind":"path","value":"download.txt"});
    let mut c = f.connection().await;
    assert!(
        c.capabilities
            .iter()
            .any(|v| v == TERMINAL_FILE_DOWNLOAD_CAPABILITY)
    );
    let realm = c.realm(Role::TerminalClient).await;
    let (ws, ws_id) = c.open_websocket(realm.realm_id).await;
    let action = prepare(
        &mut c,
        realm.realm_id,
        ws_id,
        target.clone(),
        candidate.clone(),
    )
    .await;

    let head = c
        .channel_http(
            realm.realm_id,
            ChannelKind::TerminalFileDownload,
            &get("HEAD", &action, ""),
        )
        .await;
    assert_ne!(status(&head), 200);
    let range = c
        .channel_http(
            realm.realm_id,
            ChannelKind::TerminalFileDownload,
            &get("GET", &action, "Range: bytes=0-1\r\n"),
        )
        .await;
    assert_ne!(status(&range), 200);
    let other = c.realm(Role::TerminalClient).await;
    let (other_ws, _) = c.open_websocket(other.realm_id).await;
    let wrong = c
        .channel_http(
            other.realm_id,
            ChannelKind::TerminalFileDownload,
            &get("GET", &action, ""),
        )
        .await;
    assert_ne!(status(&wrong), 200);
    let reply = c
        .channel_http(
            realm.realm_id,
            ChannelKind::TerminalFileDownload,
            &get("GET", &action, ""),
        )
        .await;
    assert_eq!(status(&reply), 200, "{}", String::from_utf8_lossy(&reply));
    assert_eq!(body(&reply), data);
    let again = c
        .channel_http(
            realm.realm_id,
            ChannelKind::TerminalFileDownload,
            &get("GET", &action, ""),
        )
        .await;
    assert_ne!(status(&again), 200);

    let open = post(
        "prepare",
        ws_id,
        json!({"target":target,"candidate":candidate,"path":"/none","revision":"wrong","purpose":"open","locality":"remote"}),
    );
    let rejected = c.http(realm.realm_id, &open).await;
    assert_ne!(status(&rejected), 200);
    let stale = prepare(
        &mut c,
        realm.realm_id,
        ws_id,
        target.clone(),
        candidate.clone(),
    )
    .await;
    f.shared().clients.cancel_connection_for_test(ws_id);
    let rejected = c
        .channel_http(
            realm.realm_id,
            ChannelKind::TerminalFileDownload,
            &get("GET", &stale, ""),
        )
        .await;
    assert_ne!(status(&rejected), 200);

    let summary = c.realm(Role::Summary).await;
    assert!(
        c.try_open(summary.realm_id, ChannelKind::TerminalFileDownload)
            .await
            .is_err()
    );
    drop((ws, other_ws));
    c.finish().await;
    f.finish().await;
}
