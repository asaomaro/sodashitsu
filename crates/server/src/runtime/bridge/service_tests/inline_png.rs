use super::*;
use base64::{
    Engine as _,
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::time::Duration;
use tokio_tungstenite::{WebSocketStream, tungstenite::Message};

type Socket = WebSocketStream<super::super::stream::MuxStream>;
const WAIT: Duration = Duration::from_secs(8);
const PNG1: &[u8] = include_bytes!("fixtures/inline-1.png");
const PNG2: &[u8] = include_bytes!("fixtures/inline-2.png");

async fn send(ws: &mut Socket, value: Value) {
    ws.send(Message::Text(value.to_string().into()))
        .await
        .unwrap();
}
async fn next(ws: &mut Socket) -> (Value, usize) {
    let message = tokio::time::timeout(WAIT, ws.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let text = message.to_text().unwrap();
    (serde_json::from_str(text).unwrap(), text.len())
}
async fn reply(ws: &mut Socket, request: Value) -> Value {
    let id = request["id"].clone();
    send(ws, request).await;
    loop {
        let (value, _) = next(ws).await;
        if value["id"] == id {
            return value;
        }
        assert_ne!(
            value["event"], "terminal_commit",
            "unexpected unacknowledged commit"
        );
    }
}
async fn input(ws: &mut Socket, pane: Uuid, run: Uuid, command: &str, id: u64) {
    let result = reply(
        ws,
        json!({"id":id,"method":"pane_input","params":{
            "pane_id":pane,"run_id":run,"data_base64":URL_SAFE_NO_PAD.encode(command)
        }}),
    )
    .await;
    assert!(result.get("error").is_none(), "{result}");
}
async fn subscribe(ws: &mut Socket, pane: Uuid, run: Uuid, opt: Option<bool>, id: u64) -> Value {
    let mut params = json!({"pane_id":pane,"run_id":run});
    if let Some(opt) = opt {
        params["inline_images"] = json!(opt);
    }
    reply(
        ws,
        json!({"id":id,"method":"pane_subscribe","params":params}),
    )
    .await
}
async fn commit(ws: &mut Socket, pane: Uuid, run: Uuid) -> (Value, usize, String) {
    let mut rows = String::new();
    let mut sequence = None;
    loop {
        let (value, length) = next(ws).await;
        match value["event"].as_str() {
            Some("terminal_begin") => {
                assert_eq!(value["pane_id"], pane.to_string());
                assert_eq!(value["run_id"], run.to_string());
                sequence = Some(value["sequence"].clone());
            }
            Some("terminal_rows") => {
                assert_eq!(Some(&value["sequence"]), sequence.as_ref());
                rows.push_str(&value.to_string());
            }
            Some("terminal_commit") => {
                assert_eq!(value["pane_id"], pane.to_string());
                assert_eq!(value["run_id"], run.to_string());
                assert_eq!(Some(&value["sequence"]), sequence.as_ref());
                return (value, length, rows);
            }
            _ => {}
        }
    }
}
async fn ack(ws: &mut Socket, pane: Uuid, run: Uuid, value: &Value) {
    send(
        ws,
        json!({"id":0,"method":"pane_ack","params":{
            "pane_id":pane,"run_id":run,"sequence":value["sequence"]
        }}),
    )
    .await;
}
async fn wait_graphics(
    ws: &mut Socket,
    pane: Uuid,
    run: Uuid,
    count: usize,
) -> (Value, usize, String) {
    tokio::time::timeout(WAIT, async {
        let mut all_rows = String::new();
        loop {
            let (value, length, rows) = commit(ws, pane, run).await;
            all_rows.push_str(&rows);
            if value["graphics"]["assets"]
                .as_array()
                .is_some_and(|assets| assets.len() == count)
            {
                return (value, length, all_rows);
            }
            ack(ws, pane, run, &value).await;
        }
    })
    .await
    .unwrap()
}
async fn close_realm(connection: &mut Connection, realm: Uuid) {
    let request = id();
    connection
        .handle
        .send_link(&Control::RealmClose {
            request_id: request,
            realm_id: realm,
        })
        .unwrap();
    let event = connection.event().await;
    assert!(
        matches!(event.control, Control::RealmClosed { request_id, realm_id } if request_id == request && realm_id == realm)
    );
    event.completion.finish(Ok(()));
}
async fn closed(ws: &mut Socket) {
    let result = tokio::time::timeout(WAIT, async {
        loop {
            match ws.next().await {
                None | Some(Err(_)) | Some(Ok(Message::Close(_))) => break,
                Some(Ok(_)) => continue,
            }
        }
    })
    .await;
    assert!(result.is_ok(), "socket remained open");
}
async fn permits(shared: &Shared, expected: usize) {
    tokio::time::timeout(WAIT, async {
        loop {
            if shared.transport_slots.available_permits() == expected {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
}
async fn other_pane(f: &Fixture) -> (Uuid, Uuid) {
    let response = f
        .f
        .client
        .post(format!("{}/api/v1/workspace-operations", f.f.server.url()))
        .header("cookie", &f.f.cookie)
        .json(
            &json!({"op":"add_tab","workspace_id":f.f.workspace,"cwd":f.f.root,"shell":"/bin/cat"}),
        )
        .send()
        .await
        .unwrap();
    assert!(response.status().is_success());
    let value: Value = response.json().await.unwrap();
    let pane: Uuid = value["pane_id"].as_str().unwrap().parse().unwrap();
    let status: Value =
        f.f.client
            .get(format!("{}/api/v1/panes/{pane}/status", f.f.server.url()))
            .header("cookie", &f.f.cookie)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
    (pane, status["run_id"].as_str().unwrap().parse().unwrap())
}

#[tokio::test]
async fn inline_png_actual_mux_pty_optin_ack_and_realm_lifetime() {
    let f = Fixture::from_http(AgentHttpFixture::with_shell().await).await;
    let (other, other_run) = other_pane(&f).await;
    let shared = f.shared();
    let before = shared.transport_slots.available_permits();
    let mut connection = f.connection().await;
    let realm = connection.realm(Role::TerminalClient).await.realm_id;
    let survivor_realm = connection.realm(Role::TerminalClient).await.realm_id;
    let summary = connection.realm(Role::Summary).await.realm_id;
    assert!(matches!(
        connection.try_open(summary, ChannelKind::Ws).await,
        Err(ErrorCode::Unauthorized)
    ));
    let (mut writer, _) = connection.open_websocket(realm).await;
    let (mut survivor, _) = connection.open_websocket(survivor_realm).await;
    let mut payload = Vec::new();
    payload.extend_from_slice(b"\r\nREMOTE-PNG-BEGIN\r\n");
    for png in [PNG1, PNG2] {
        payload.extend_from_slice(
            format!(
                "\x1b]1337;File=inline=1;size={};width=2;height=1;preserveAspectRatio=0:{}\x07",
                png.len(),
                STANDARD.encode(png)
            )
            .as_bytes(),
        );
        payload.extend_from_slice(b"\r\n");
    }
    payload.extend_from_slice(b"REMOTE-PNG-END\r\n");
    std::fs::write(f.f.root.join("inline-output"), payload).unwrap();
    input(
        &mut writer,
        f.f.pane,
        f.f.run,
        "stty -echo; cat inline-output; touch inline-ready\n",
        1,
    )
    .await;
    tokio::time::timeout(WAIT, async {
        while !f.f.root.join("inline-ready").exists() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    assert!(
        subscribe(&mut writer, f.f.pane, id(), Some(true), 2)
            .await
            .get("error")
            .is_some()
    );
    assert_eq!(
        subscribe(&mut writer, f.f.pane, f.f.run, Some(true), 3).await["result"]["subscribed"],
        true
    );
    let (image, length, rows) = wait_graphics(&mut writer, f.f.pane, f.f.run, 2).await;
    let assets = image["graphics"]["assets"].as_array().unwrap();
    assert_eq!(assets.len(), 2);
    assert!(
        length > 65536 && length <= 1024 * 1024,
        "commit bytes: {length}"
    );
    for png in [PNG1, PNG2] {
        assert!(
            assets
                .iter()
                .any(|asset| asset["data"] == STANDARD.encode(png))
        );
    }
    assert!(
        rows.contains("REMOTE-PNG-BEGIN") && rows.contains("REMOTE-PNG-END"),
        "{rows}"
    );
    ack(&mut writer, f.f.pane, f.f.run, &image).await;
    input(
        &mut writer,
        f.f.pane,
        f.f.run,
        "printf 'AFTER-ACK-INPUT\\n'\n",
        4,
    )
    .await;
    let (updated, _, rows) = commit(&mut writer, f.f.pane, f.f.run).await;
    assert!(rows.contains("AFTER-ACK-INPUT"), "{rows}");
    ack(&mut writer, f.f.pane, f.f.run, &updated).await;
    for (opt, request_id) in [(None, 5), (Some(false), 6)] {
        assert_eq!(
            subscribe(&mut writer, f.f.pane, f.f.run, opt, request_id).await["result"]["subscribed"],
            true
        );
        let (text, _, rows) = commit(&mut writer, f.f.pane, f.f.run).await;
        assert!(text.get("graphics").is_none());
        assert!(rows.contains("REMOTE-PNG-BEGIN"));
        ack(&mut writer, f.f.pane, f.f.run, &text).await;
    }
    assert_eq!(
        subscribe(&mut survivor, other, other_run, None, 10).await["result"]["subscribed"],
        true
    );
    let (initial, _, _) = commit(&mut survivor, other, other_run).await;
    ack(&mut survivor, other, other_run, &initial).await;
    close_realm(&mut connection, realm).await;
    closed(&mut writer).await;
    drop(writer);
    permits(&shared, before - 1).await;
    assert!(matches!(
        connection.try_open(realm, ChannelKind::Ws).await,
        Err(ErrorCode::Unauthorized)
    ));
    input(
        &mut survivor,
        other,
        other_run,
        "survivor-after-realm\n",
        11,
    )
    .await;
    let (updated, _, rows) = commit(&mut survivor, other, other_run).await;
    assert!(rows.contains("survivor-after-realm"), "{rows}");
    ack(&mut survivor, other, other_run, &updated).await;
    close_realm(&mut connection, survivor_realm).await;
    closed(&mut survivor).await;
    drop(survivor);
    permits(&shared, before).await;
    connection.finish().await;
    drop(shared);
    f.finish().await;
}

#[tokio::test]
async fn inline_png_actual_mux_ack_timeout_releases_only_its_socket() {
    let f = Fixture::from_http(AgentHttpFixture::with_shell().await).await;
    let (other, other_run) = other_pane(&f).await;
    let shared = f.shared();
    let before = shared.transport_slots.available_permits();
    let mut connection = f.connection().await;
    let realm = connection.realm(Role::TerminalClient).await.realm_id;
    let (mut stalled, _) = connection.open_websocket(realm).await;
    let (mut survivor, _) = connection.open_websocket(realm).await;
    let image = format!(
        "\x1b]1337;File=inline=1;size={};width=2;height=1;preserveAspectRatio=0:{}\x07\r\n",
        PNG1.len(),
        STANDARD.encode(PNG1)
    );
    std::fs::write(f.f.root.join("timeout-output"), image).unwrap();
    input(
        &mut stalled,
        f.f.pane,
        f.f.run,
        "stty -echo; cat timeout-output; touch timeout-ready\n",
        9,
    )
    .await;
    tokio::time::timeout(WAIT, async {
        while !f.f.root.join("timeout-ready").exists() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(
        subscribe(&mut stalled, f.f.pane, f.f.run, Some(true), 1).await["result"]["subscribed"],
        true
    );
    let (unacked, _, _) = wait_graphics(&mut stalled, f.f.pane, f.f.run, 1).await;
    assert_eq!(unacked["graphics"]["assets"].as_array().unwrap().len(), 1);
    assert_eq!(
        subscribe(&mut survivor, other, other_run, None, 2).await["result"]["subscribed"],
        true
    );
    let (initial, _, _) = commit(&mut survivor, other, other_run).await;
    ack(&mut survivor, other, other_run, &initial).await;
    closed(&mut stalled).await;
    drop(stalled);
    permits(&shared, before - 1).await;
    input(
        &mut survivor,
        other,
        other_run,
        "survivor-after-timeout\n",
        3,
    )
    .await;
    let (updated, _, rows) = commit(&mut survivor, other, other_run).await;
    assert!(rows.contains("survivor-after-timeout"), "{rows}");
    ack(&mut survivor, other, other_run, &updated).await;
    close_realm(&mut connection, realm).await;
    closed(&mut survivor).await;
    drop(survivor);
    permits(&shared, before).await;
    connection.finish().await;
    drop(shared);
    f.finish().await;
}
