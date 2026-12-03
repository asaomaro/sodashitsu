//! Real WS consumer tests. Author commands enter the actual Broker/NativeAuthority;
//! full SDK producer + served Vue/frame acceptance belongs to the family integration.
use super::settings::tests::{Fixture, directory};
use super::*;
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use sodashitsu_extension_host::request::parse_request;
use std::{collections::VecDeque, os::unix::fs::PermissionsExt};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream,
    tungstenite::{Message, client::IntoClientRequest},
};
type Socket = WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>;
struct Screen {
    f: Fixture,
    context: RunContext,
    pane: Id,
    target: Target,
    socket: Option<Socket>,
    connection: uuid::Uuid,
    inbox: VecDeque<Value>,
    request: u32,
    closed: Option<u16>,
}
impl Screen {
    async fn new(script: bool) -> Self {
        let path = directory();
        std::fs::write(path.join("extensions.json"),json!({"schema_version":1,"extensions":[{"id":"fixture","allow":["script-html"],"execution":{"kind":"native","program":"/bin/sleep","args":["60"]}}]}).to_string()).unwrap();
        std::fs::set_permissions(
            path.join("extensions.json"),
            std::fs::Permissions::from_mode(0o600),
        )
        .unwrap();
        let mut f = Fixture::open(path).await;
        if script {
            let mut ticket = f
                .broker()
                .change_preferences(
                    f.grant(),
                    settings::Change {
                        version: f.document().version,
                        script_html_enabled: true,
                    },
                )
                .unwrap();
            assert!(matches!(
                ticket.wait().await,
                settings::Progress::Finished(settings::Report { error: None, .. })
            ));
        }
        let pane = Id::parse(
            f.server
                .shared
                .panes
                .call(
                    f.secret.clone(),
                    crate::runtime::panes::Operation::Create {
                        cwd: f.path.to_str().unwrap().into(),
                        shell: "/bin/sh".into(),
                    },
                )
                .await
                .unwrap()["pane_id"]
                .as_str()
                .unwrap(),
        )
        .unwrap();
        tokio::time::timeout(Duration::from_secs(5), async {
            while f.server.shared.extensions.view()["ready"] != true {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        let context = tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let context = f
                    .broker()
                    .state
                    .lock()
                    .unwrap()
                    .contexts
                    .values()
                    .next()
                    .cloned();
                if let Some(context) = context {
                    break context;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        let request=parse_request(&json!({"id":1,"method":"display.set","params":{"paneId":pane,"name":"status","kind":"panel","format":if script{"script-html"}else{"text"},"content":"private author content"}}).to_string()).unwrap();
        let metadata = f.broker().handle(&context, &request).unwrap().unwrap();
        let target=Target::from_value(&json!({"pane_id":metadata["display"]["pane_id"],"id":metadata["display"]["id"],"version":metadata["display"]["version"]})).unwrap();
        let cookie = f
            .server
            .shared
            .auth
            .cookies()
            .build_set(&f.secret, false)
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_owned();
        let mut request = format!(
            "{}/api/v1/ws",
            f.server.url().replacen("http://", "ws://", 1)
        )
        .into_client_request()
        .unwrap();
        request
            .headers_mut()
            .insert("cookie", cookie.parse().unwrap());
        request
            .headers_mut()
            .insert("origin", f.server.url().parse().unwrap());
        request
            .headers_mut()
            .insert("sec-websocket-protocol", "soda.v1".parse().unwrap());
        let (mut socket, _) = tokio_tungstenite::connect_async(request).await.unwrap();
        let welcome: Value =
            serde_json::from_str(socket.next().await.unwrap().unwrap().to_text().unwrap()).unwrap();
        assert_eq!(welcome["event"], "welcome");
        let connection = uuid::Uuid::parse_str(welcome["connection_id"].as_str().unwrap()).unwrap();
        drop(f.client.take());
        Self {
            f,
            context,
            pane,
            target,
            socket: Some(socket),
            connection,
            inbox: VecDeque::new(),
            request: 0,
            closed: None,
        }
    }
    fn grant(&self) -> crate::runtime::lifecycle::ConnectionGrant {
        self.f
            .server
            .shared
            .clients
            .connection(
                &self.f.server.shared.auth,
                self.f.secret.clone(),
                self.connection,
            )
            .unwrap()
    }
    async fn wire(&mut self) -> Option<Value> {
        let message = tokio::time::timeout(Duration::from_secs(5), self.socket.as_mut()?.next())
            .await
            .ok()??
            .ok()?;
        match message {
            Message::Text(text) => serde_json::from_str(&text).ok(),
            Message::Close(frame) => {
                self.closed = frame.map(|frame| frame.code.into());
                None
            }
            _ => None,
        }
    }
    async fn rpc(&mut self, method: &str, params: Option<Value>) -> Option<Value> {
        self.request += 1;
        let id = self.request;
        let mut message = json!({"id":id,"method":method});
        if let Some(params) = params {
            message["params"] = params;
        }
        self.socket
            .as_mut()?
            .send(Message::Text(message.to_string().into()))
            .await
            .ok()?;
        loop {
            let value = self.wire().await?;
            if value["id"] == id {
                return Some(value);
            }
            if self.inbox.len() >= 128 {
                return None;
            }
            self.inbox.push_back(value);
        }
    }
    async fn event(&mut self, name: &str) -> Option<Value> {
        if let Some(index) = self.inbox.iter().position(|value| value["event"] == name) {
            return self.inbox.remove(index);
        }
        loop {
            let value = self.wire().await?;
            if value["event"] == name {
                return Some(value);
            }
            if self.inbox.len() >= 128 {
                return None;
            }
            self.inbox.push_back(value);
        }
    }
    async fn subscribe(&mut self) -> Id {
        let reply=self.rpc("display_subscribe",Some(json!({"pane_ids":[self.pane],"capabilities":{"panel":true,"band":true,"actions":true,"script_html":true,"collapse":true}}))).await.unwrap();
        Id::parse(reply["result"]["subscription"].as_str().unwrap()).unwrap()
    }
    async fn ack(&mut self, message: &Value) {
        self.socket.as_mut().unwrap().send(Message::Text(json!({"id":0,"method":"display_ack","params":{"subscription":message["subscription"],"message_id":message["message_id"]}}).to_string().into())).await.unwrap();
    }
    fn target_value(&self) -> Value {
        json!({"pane_id":self.pane,"id":self.target.id(),"version":self.target.version()})
    }
    async fn ready(&mut self, subscription: Id) -> Option<Value> {
        let mut target = self.target_value();
        target["subscription"] = json!(subscription);
        target["state"] = json!("ready");
        self.rpc("display_frame", Some(target)).await
    }
    fn send(&self, data: Value) -> Value {
        self.command(
            "display.send",
            json!({"paneId":self.pane,"name":"status","data":data}),
        )
    }
    fn command(&self, method: &str, params: Value) -> Value {
        self.f
            .broker()
            .handle(
                &self.context,
                &parse_request(&json!({"id":1,"method":method,"params":params}).to_string())
                    .unwrap(),
            )
            .unwrap()
            .unwrap()
    }
    async fn finish(mut self) {
        if let Some(mut socket) = self.socket.take() {
            let _ = tokio::time::timeout(Duration::from_secs(1), socket.close(None)).await;
        }
        self.f.finish().await;
    }
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_ws_subscription_metadata_ready_and_exact_data_json_use_one_ack_window() {
    let mut screen = Screen::new(true).await;
    let subscription = screen.subscribe().await;
    let metadata = screen.event("displays_changed").await.unwrap();
    let no_body = !metadata.to_string().contains("private author content");
    let before = screen.send(json!({"n":u64::MAX}));
    let ready = screen.ready(subscription).await.unwrap();
    let accepted = screen.send(json!({"max":u64::MAX,"min":i64::MIN}));
    let held = tokio::time::timeout(
        Duration::from_millis(30),
        screen.socket.as_mut().unwrap().next(),
    )
    .await
    .is_err();
    screen.ack(&metadata).await;
    let data = screen.event("display_message").await.unwrap();
    let exact = data["data_json"].as_str().unwrap().to_owned();
    screen.ack(&data).await;
    let ping = screen.rpc("ping", None).await.unwrap();
    screen.finish().await;
    assert!(no_body && held);
    assert_eq!(before["queued"], 0);
    assert_eq!(ready["result"]["registered"], true);
    assert_eq!(accepted["queued"], 1);
    assert_eq!(data["subscription"], json!(subscription));
    assert!(exact.contains("18446744073709551615") && exact.contains("-9223372036854775808"));
    assert_eq!(ping["result"]["pong"], true);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_ws_replacing_subscription_rejects_old_ready_and_old_ack_cannot_unlock_a_new_flight()
{
    let mut screen = Screen::new(true).await;
    let first = screen.subscribe().await;
    let old = screen.event("displays_changed").await.unwrap();
    let second = screen.subscribe().await;
    let current = screen.event("displays_changed").await.unwrap();
    let stale = screen.ready(first).await.unwrap();
    let ready = screen.ready(second).await.unwrap();
    let accepted = screen.send(json!("current"));
    let mut wrong = old.clone();
    wrong["message_id"] = current["message_id"].clone();
    screen.ack(&wrong).await;
    let ping = screen.rpc("ping", None).await.unwrap();
    let early = screen
        .inbox
        .iter()
        .any(|value| value["event"] == "display_message");
    let held = tokio::time::timeout(
        Duration::from_millis(30),
        screen.socket.as_mut().unwrap().next(),
    )
    .await
    .is_err();
    screen.ack(&current).await;
    let data = screen.event("display_message").await.unwrap();
    screen.ack(&data).await;
    screen.finish().await;
    assert_ne!(first, second);
    assert_eq!(stale["error"]["code"], "conflict");
    assert_eq!(ready["result"]["registered"], true);
    assert_eq!(accepted["queued"], 1);
    assert!(held && !early);
    assert_eq!(ping["result"]["pong"], true);
    assert_eq!(data["subscription"], json!(second));
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sixty_four_frame_declarations_do_not_hit_the_generic_twenty_rpc_rate() {
    let mut screen = Screen::new(false).await;
    let subscription = screen.subscribe().await;
    let metadata = screen.event("displays_changed").await.unwrap();
    screen.ack(&metadata).await;
    let mut count = 0;
    for _ in 0..64 {
        if screen
            .ready(subscription)
            .await
            .is_some_and(|value| value["result"]["registered"] == true)
        {
            count += 1;
        } else {
            break;
        }
    }
    screen.finish().await;
    assert_eq!(count, 64);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn no_ack_on_actual_ws_closes_with_1013_and_reclaims_the_physical_view() {
    let mut screen = Screen::new(false).await;
    screen.subscribe().await;
    let _ = screen.event("displays_changed").await.unwrap();
    while screen.wire().await.is_some() {}
    let code = screen.closed;
    let connection = screen.connection;
    let reclaimed = tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            if !screen
                .f
                .broker()
                .state
                .lock()
                .unwrap()
                .views
                .slots
                .contains_key(&connection)
            {
                break true;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap_or(false);
    screen.finish().await;
    assert_eq!(code, Some(1013));
    assert!(reclaimed);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn raw_nested_duplicate_ws_fields_are_rejected_instead_of_being_normalized() {
    let mut screen = Screen::new(false).await;
    let raw = format!(
        "{{\"id\":1,\"method\":\"display_subscribe\",\"params\":{{\"pane_ids\":[\"{}\"],\"capabilities\":{{\"panel\":true,\"panel\":false,\"band\":true,\"actions\":true,\"script_html\":true,\"collapse\":true}}}}}}",
        screen.pane
    );
    screen
        .socket
        .as_mut()
        .unwrap()
        .send(Message::Text(raw.into()))
        .await
        .unwrap();
    while screen.wire().await.is_some() {}
    let code = screen.closed;
    screen.finish().await;
    assert_eq!(code, Some(1008));
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_auth_revocation_reclaims_ws_view_and_rejects_the_next_live_body_chunk() {
    let mut screen = Screen::new(true).await;
    let value=screen.command("display.set",json!({"paneId":screen.pane,"name":"status","kind":"panel","format":"script-html","content":"private".repeat(12000)}));
    screen.target=Target::from_value(&json!({"pane_id":value["display"]["pane_id"],"id":value["display"]["id"],"version":value["display"]["version"]})).unwrap();
    let subscription = screen.subscribe().await;
    let metadata = screen.event("displays_changed").await.unwrap();
    screen.ack(&metadata).await;
    screen.ready(subscription).await.unwrap();
    let grant = screen.grant();
    let mut body = screen
        .f
        .broker()
        .content(grant.clone(), screen.target)
        .unwrap()
        .into_body()
        .into_data_stream();
    let initial = body.next().await.unwrap().unwrap();
    crate::runtime::auth_command(
        &screen.f.server.shared.auth,
        crate::auth::Command::ResetToken,
    )
    .await
    .unwrap();
    while screen.wire().await.is_some() {}
    let rejected = body.next().await.unwrap().is_err();
    drop(body);
    let invalid = grant.check().is_err();
    let connection = screen.connection;
    let reclaimed = tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            if !screen
                .f
                .broker()
                .state
                .lock()
                .unwrap()
                .views
                .slots
                .contains_key(&connection)
            {
                break true;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap_or(false);
    let returned = screen.f.broker().body_readers.available_permits();
    screen.finish().await;
    assert_eq!(initial.len(), 16 * 1024);
    assert!(rejected && invalid && reclaimed);
    assert_eq!(returned, 4);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn old_closed_frame_does_not_remove_a_fresh_version_and_sent_credit_waits_for_its_ack() {
    let mut screen = Screen::new(true).await;
    let subscription = screen.subscribe().await;
    let metadata = screen.event("displays_changed").await.unwrap();
    screen.ack(&metadata).await;
    screen.ready(subscription).await.unwrap();
    screen.send(json!("old"));
    let old_data = screen.event("display_message").await.unwrap();
    let old_target = screen.target;
    let value=screen.command("display.set",json!({"paneId":screen.pane,"name":"status","kind":"panel","format":"script-html","content":"new"}));
    screen.target=Target::from_value(&json!({"pane_id":value["display"]["pane_id"],"id":value["display"]["id"],"version":value["display"]["version"]})).unwrap();
    let current = screen.target;
    let ready = screen.ready(subscription).await.unwrap();
    let closed=screen.rpc("display_frame",Some(json!({"subscription":subscription,"pane_id":old_target.pane(),"id":old_target.id(),"version":old_target.version(),"state":"closed"}))).await.unwrap();
    let accepted = screen.send(json!("new"));
    let held = tokio::time::timeout(
        Duration::from_millis(30),
        screen.socket.as_mut().unwrap().next(),
    )
    .await
    .is_err();
    screen.ack(&old_data).await;
    let updated = screen.event("displays_changed").await.unwrap();
    screen.ack(&updated).await;
    let data = screen.event("display_message").await.unwrap();
    screen.ack(&data).await;
    screen.finish().await;
    assert_eq!(ready["result"]["registered"], true);
    assert_eq!(closed["result"]["registered"], false);
    assert_eq!(accepted["queued"], 1);
    assert!(held);
    assert_eq!(updated["displays"][0]["version"], json!(current.version()));
    assert_eq!(data["version"], json!(current.version()));
    assert_eq!(data["data_json"], "\"new\"");
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pty_and_extension_display_ack_windows_remain_independent_on_the_same_socket() {
    let mut screen = Screen::new(false).await;
    screen.subscribe().await;
    let metadata = screen.event("displays_changed").await.unwrap();
    let info = screen
        .f
        .server
        .shared
        .panes
        .call(
            screen.f.secret.clone(),
            crate::runtime::panes::Operation::Info(screen.pane.as_uuid()),
        )
        .await
        .unwrap();
    let run = info["run_id"].clone();
    let subscribed = screen
        .rpc(
            "pane_subscribe",
            Some(json!({"pane_id":screen.pane,"run_id":run})),
        )
        .await
        .unwrap();
    let terminal = screen.event("terminal_commit").await.unwrap();
    screen.ack(&metadata).await;
    let value=screen.command("display.set",json!({"paneId":screen.pane,"name":"status","kind":"panel","format":"text","content":"updated"}));
    let updated = screen.event("displays_changed").await.unwrap();
    screen.ack(&updated).await;
    screen.socket.as_mut().unwrap().send(Message::Text(json!({"id":0,"method":"pane_ack","params":{"pane_id":terminal["pane_id"],"run_id":terminal["run_id"],"sequence":terminal["sequence"]}}).to_string().into())).await.unwrap();
    let ping = screen.rpc("ping", None).await.unwrap();
    screen.finish().await;
    assert_eq!(subscribed["result"]["subscribed"], true);
    assert_eq!(terminal["run_id"], run);
    assert_eq!(
        updated["displays"][0]["version"],
        value["display"]["version"]
    );
    assert_eq!(ping["result"]["pong"], true);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_idle_actual_ws_is_woken_by_author_data_without_any_client_ping_or_ack_in_flight() {
    let mut screen = Screen::new(true).await;
    let subscription = screen.subscribe().await;
    let metadata = screen.event("displays_changed").await.unwrap();
    screen.ack(&metadata).await;
    screen.ready(subscription).await.unwrap();
    let ping = screen.rpc("ping", None).await.unwrap();
    // read-only barrierと短いquiescenceで、ACK/RPCの処理がproducer送信を代わりに起こす経路を除く。
    tokio::time::sleep(Duration::from_millis(30)).await;
    let accepted = screen.send(json!("wake"));
    let data = screen.event("display_message").await;
    if let Some(data) = &data {
        screen.ack(data).await;
    }
    screen.finish().await;
    assert_eq!(ping["result"]["pong"], true);
    assert_eq!(accepted["queued"], 1);
    assert!(data.is_some());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_ws_metadata_preserves_issuance_and_author_placement() {
    let mut screen = Screen::new(false).await;
    screen.command("display.set", json!({"paneId":screen.pane,"name":"earlier-alphabetically","kind":"band","format":"text","content":"b","edge":"bottom"}));
    screen.command("display.set", json!({"paneId":screen.pane,"name":"status","kind":"panel","format":"text","content":"updated","dock":"float"}));
    screen.subscribe().await;
    let message = screen.event("displays_changed").await.unwrap();
    let entries = message["displays"].as_array().unwrap();
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0]["name"], "status");
    assert_eq!(entries[0]["dock"], "float");
    assert_eq!(entries[1]["name"], "earlier-alphabetically");
    assert_eq!(entries[1]["edge"], "bottom");
    screen.ack(&message).await;
    screen.finish().await;
}
