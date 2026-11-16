use super::settings::tests::{Fixture, directory};
use super::*;
use crate::runtime::panes;
use futures_util::StreamExt;
use serde_json::{Value, json};
use sodashitsu_extension_host::request::parse_request;
use std::os::unix::fs::PermissionsExt;
struct Screen {
    f: Fixture,
    context: RunContext,
    pane: Id,
    target: Target,
    view: Option<view_api::ViewLease>,
    subscription: Id,
}
fn cookie(f: &Fixture) -> String {
    f.server
        .shared
        .auth
        .cookies()
        .build_set(&f.secret, false)
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned()
}
fn http_client() -> reqwest::Client {
    let _ = rustls::crypto::ring::default_provider().install_default();
    reqwest::Client::builder()
        .no_proxy()
        .retry(reqwest::retry::never())
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(8))
        .build()
        .unwrap()
}
fn request(f: &Fixture, path: &str) -> reqwest::RequestBuilder {
    http_client()
        .post(format!("{}/api/v1/{path}", f.server.url()))
        .header("origin", f.server.url())
        .header("cookie", cookie(f))
        .header(
            "soda-connection-id",
            f.client.as_ref().unwrap().id().to_string(),
        )
}
async fn post(f: &Fixture, path: &str, value: Value) -> reqwest::Response {
    request(f, path).json(&value).send().await.unwrap()
}
async fn operation(f: &Fixture, id: Id, settings: bool) -> Value {
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let value = post(
                f,
                if settings {
                    "display-settings/operation"
                } else {
                    "displays/operation"
                },
                json!({"operation_id":id}),
            )
            .await
            .json::<Value>()
            .await
            .unwrap();
            if matches!(
                value["status"].as_str(),
                Some("succeeded" | "rejected" | "uncertain")
            ) {
                return value;
            }
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    })
    .await
    .unwrap()
}
impl Screen {
    async fn new(format: &str, content: &str) -> Self {
        let path = directory();
        std::fs::write(path.join("extensions.json"),json!({"schema_version":1,"extensions":[{"id":"fixture","allow":["script-html"],"execution":{"kind":"native","program":"/bin/sleep","args":["60"]}}]}).to_string()).unwrap();
        std::fs::set_permissions(
            path.join("extensions.json"),
            std::fs::Permissions::from_mode(0o600),
        )
        .unwrap();
        let f = Fixture::open(path).await;
        if format == "script-html" {
            let id = Id::new().unwrap();
            let response=post(&f,"display-settings/change",json!({"operation_id":id,"version":f.document().version,"script_html_enabled":true})).await;
            assert_eq!(response.status(), 202);
            assert_eq!(operation(&f, id, true).await["status"], "succeeded");
        }
        let pane = Id::parse(
            f.server
                .shared
                .panes
                .call(
                    f.secret.clone(),
                    panes::Operation::Create {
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
                if let Some(context) = f
                    .broker()
                    .state
                    .lock()
                    .unwrap()
                    .contexts
                    .values()
                    .next()
                    .cloned()
                {
                    break context;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        let mut screen = Self {
            f,
            context,
            pane,
            target: Target::new(pane, Id::new().unwrap(), Id::new().unwrap()),
            view: None,
            subscription: Id::new().unwrap(),
        };
        screen.target = screen.set(format, content);
        let view = screen.f.broker().attach_view(screen.f.grant()).unwrap();
        screen.subscription=view.subscribe(&json!({"pane_ids":[pane],"capabilities":{"panel":true,"band":true,"actions":true,"script_html":true,"collapse":true}})).unwrap();
        screen.view = Some(view);
        screen
    }
    fn call(&self, method: &str, params: Value) -> Value {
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
    fn set(&self, format: &str, content: &str) -> Target {
        let value=self.call("display.set",json!({"paneId":self.pane,"name":"status","kind":"panel","format":format,"content":content}));
        Target::from_value(&json!({"pane_id":value["display"]["pane_id"],"id":value["display"]["id"],"version":value["display"]["version"]})).unwrap()
    }
    fn target(&self) -> Value {
        json!({"pane_id":self.target.pane(),"id":self.target.id(),"version":self.target.version()})
    }
    fn action(&self, id: Id) -> Value {
        let mut value = self.target();
        value["operation_id"] = json!(id);
        value["action"] = json!("click");
        value
    }
    fn ready(&self) {
        let mut value = self.target();
        value["subscription"] = json!(self.subscription);
        value["state"] = json!("ready");
        self.view.as_ref().unwrap().frame(&value).unwrap();
    }
    async fn finish(mut self) {
        drop(self.view.take());
        self.f.finish().await;
    }
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn current_http_content_is_raw_bounded_utf8_before_frame_ready_and_has_exact_target_headers()
{
    let text = "こんにちは\n".repeat(4000);
    let screen = Screen::new("text", &text).await;
    let response = post(&screen.f, "displays/content", screen.target()).await;
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = response.bytes().await.unwrap();
    let denied = post(
        &screen.f,
        "displays/action",
        screen.action(Id::new().unwrap()),
    )
    .await
    .status();
    screen.ready();
    let accepted = post(
        &screen.f,
        "displays/action",
        screen.action(Id::new().unwrap()),
    )
    .await
    .status();
    let target = screen.target;
    screen.finish().await;
    assert_eq!(status, 200);
    assert_eq!(bytes.as_ref(), text.as_bytes());
    assert_eq!(headers["content-type"], "text/plain; charset=utf-8");
    assert_eq!(headers["cache-control"], "no-store");
    assert_eq!(headers["x-content-type-options"], "nosniff");
    assert_eq!(headers["soda-display-id"], target.id().to_string());
    assert_eq!(
        headers["soda-display-version"],
        target.version().to_string()
    );
    assert_eq!(headers["soda-display-bytes"], text.len().to_string());
    assert_eq!(denied, 401);
    assert_eq!(accepted, 202);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn body_limits_include_active_streams_and_reclaim_only_on_actual_body_drop_after_version_invalidation()
 {
    let screen = Screen::new("text", &"body".repeat(20000)).await;
    let broker = screen.f.broker();
    let first = broker.content(screen.f.grant(), screen.target).unwrap();
    let second = broker.content(screen.f.grant(), screen.target).unwrap();
    let connection_full = matches!(
        broker.content(screen.f.grant(), screen.target),
        Err(Error::Busy)
    );
    let client = screen
        .f
        .server
        .shared
        .clients
        .register(&screen.f.server.shared.auth, screen.f.secret.clone())
        .unwrap();
    let view = broker
        .attach_view(client.grant(&screen.f.server.shared.auth).unwrap())
        .unwrap();
    view.subscribe(&json!({"pane_ids":[screen.pane],"capabilities":{"panel":true,"band":true,"actions":true,"script_html":true,"collapse":true}})).unwrap();
    let third = broker
        .content(
            client.grant(&screen.f.server.shared.auth).unwrap(),
            screen.target,
        )
        .unwrap();
    let fourth = broker
        .content(
            client.grant(&screen.f.server.shared.auth).unwrap(),
            screen.target,
        )
        .unwrap();
    let global_before = broker.body_readers.available_permits();
    let mut stream = first.into_body().into_data_stream();
    let initial = stream.next().await.unwrap().unwrap();
    let held_after_chunk = broker.body_readers.available_permits();
    let next = screen.set("text", "new");
    let stale_chunk = stream.next().await.unwrap().is_err();
    let held_after_error = broker.body_readers.available_permits();
    drop(stream);
    let after_drop = broker.body_readers.available_permits();
    let stale_rejected = broker.content(screen.f.grant(), screen.target).is_err();
    drop(second);
    let current = broker.content(screen.f.grant(), next).unwrap();
    drop(current);
    drop(third);
    drop(fourth);
    let all_free = broker.body_readers.available_permits();
    drop(view);
    drop(client);
    screen.finish().await;
    assert!(connection_full);
    assert_eq!(global_before, 0);
    assert_eq!(initial.len(), 16 * 1024);
    assert_eq!(held_after_chunk, 0);
    assert!(stale_chunk && stale_rejected);
    assert_eq!(held_after_error, 0);
    assert_eq!(after_drop, 1);
    assert_eq!(all_free, 4);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn http_settings_known_id_and_full_intent_never_replay_and_result_is_read_only() {
    let f = Fixture::new(None).await;
    let original = f.document();
    let id = Id::new().unwrap();
    let read = post(&f, "display-settings/read", json!({}))
        .await
        .json::<Value>()
        .await
        .unwrap();
    let initial_missing = !f.path.join("preferences.json").exists();
    let change = json!({"operation_id":id,"version":original.version,"script_html_enabled":true});
    let status = post(&f, "display-settings/change", change.clone())
        .await
        .status();
    let result = operation(&f, id, true).await;
    let bytes = std::fs::read(f.path.join("preferences.json")).unwrap();
    let same = post(&f, "display-settings/change", change).await.status();
    let different = post(
        &f,
        "display-settings/change",
        json!({"operation_id":id,"version":original.version,"script_html_enabled":false}),
    )
    .await
    .status();
    let repeated = operation(&f, id, true).await;
    let unchanged = std::fs::read(f.path.join("preferences.json")).unwrap() == bytes;
    let wrong_domain = post(&f, "displays/operation", json!({"operation_id":id}))
        .await
        .status();
    f.finish().await;
    assert_eq!(read["version"], json!(original.version));
    assert!(initial_missing);
    assert_eq!(status, 202);
    assert_eq!(result["status"], "succeeded");
    assert_eq!(result["effect"], "applied");
    assert!(result.get("intent").is_none());
    assert_eq!(same, 409);
    assert_eq!(different, 409);
    assert_eq!(repeated, result);
    assert!(unchanged);
    assert_eq!(wrong_domain, 404);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn http_action_requires_prepared_target_and_enqueues_once_without_claiming_child_execution() {
    let screen = Screen::new("text", "body").await;
    let before_id = Id::new().unwrap();
    let before = post(&screen.f, "displays/action", screen.action(before_id))
        .await
        .status();
    let rejected = operation(&screen.f, before_id, false).await;
    screen.ready();
    let id = Id::new().unwrap();
    let mut action = screen.action(id);
    action["data"] = json!({"name":"private form value"});
    let first = post(&screen.f, "displays/action", action.clone())
        .await
        .status();
    let result = operation(&screen.f, id, false).await;
    let repeated = post(&screen.f, "displays/action", action).await.status();
    let old_target = screen.target;
    let new = screen.set("text", "new");
    let stale = post(
        &screen.f,
        "displays/action",
        screen.action(Id::new().unwrap()),
    )
    .await
    .status();
    let fresh_content = post(
        &screen.f,
        "displays/content",
        json!({"pane_id":new.pane(),"id":new.id(),"version":new.version()}),
    )
    .await
    .status();
    screen.finish().await;
    assert_eq!(before, 401);
    assert_eq!(rejected["status"], "rejected");
    assert_eq!(rejected["effect"], "none");
    assert_eq!(first, 202);
    assert_eq!(result["effect"], "enqueued");
    assert_eq!(result["status"], "succeeded");
    assert!(!result.to_string().contains("private form value"));
    assert_eq!(repeated, 409);
    assert_eq!(stale, 404);
    assert_eq!(fresh_content, 200);
    assert_ne!(old_target.version(), new.version());
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dismiss_and_render_failure_report_work_before_ready_and_only_close_the_current_version() {
    let mut screen = Screen::new("html", "<b>body</b>").await;
    let mut dismiss = screen.target();
    dismiss["operation_id"] = json!(Id::new().unwrap());
    let dismissed = post(&screen.f, "displays/dismiss", dismiss).await.status();
    let closed = screen
        .f
        .broker()
        .content(screen.f.grant(), screen.target)
        .is_err();
    screen.target = screen.set("html", "<b>new</b>");
    let mut report = screen.target();
    report["operation_id"] = json!(Id::new().unwrap());
    report["reason"] = json!("arbitrary");
    let invalid = post(&screen.f, "displays/report", report.clone())
        .await
        .status();
    let remained = screen
        .f
        .broker()
        .content(screen.f.grant(), screen.target)
        .is_ok();
    report["reason"] = json!("render_failed");
    let failed = post(&screen.f, "displays/report", report).await.status();
    let removed = screen
        .f
        .broker()
        .content(screen.f.grant(), screen.target)
        .is_err();
    screen.finish().await;
    assert_eq!(dismissed, 202);
    assert!(closed && remained && removed);
    assert_eq!(invalid, 400);
    assert_eq!(failed, 202);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn only_action_uses_the_authenticated_16k_exception_and_native_action_data_remains_8k() {
    let screen = Screen::new("text", "body").await;
    screen.ready();
    let mut action = screen.action(Id::new().unwrap());
    action["data"] = json!({"x":"a".repeat(8050)});
    let size = action.to_string().len();
    let accepted = post(&screen.f, "displays/action", action.clone())
        .await
        .status();
    action["operation_id"] = json!(Id::new().unwrap());
    action["data"] = json!({"x":"a".repeat(8200)});
    let native_limit = post(&screen.f, "displays/action", action.clone())
        .await
        .status();
    action["data"] = json!({"x":"a".repeat(17000)});
    let outer_limit = post(&screen.f, "displays/action", action).await.status();
    let normal = post(&screen.f, "displays/content", json!({"x":"a".repeat(9000)}))
        .await
        .status();
    let unauthenticated = http_client()
        .post(format!("{}/api/v1/displays/action", screen.f.server.url()))
        .header("origin", screen.f.server.url())
        .header("content-type", "application/json")
        .body("x".repeat(20000))
        .send()
        .await
        .unwrap()
        .status();
    screen.finish().await;
    assert!(size > 8192 && size < 16384);
    assert_eq!(accepted, 202);
    assert_eq!(native_limit, 413);
    assert_eq!(outer_limit, 413);
    assert_eq!(normal, 413);
    assert_eq!(unauthenticated, 401);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn body_chunks_reject_lease_drop_source_change_and_unsubscribe_before_more_author_bytes() {
    for cause in 0..3 {
        let mut screen = Screen::new("text", &"private".repeat(10000)).await;
        let mut stream = screen
            .f
            .broker()
            .content(screen.f.grant(), screen.target)
            .unwrap()
            .into_body()
            .into_data_stream();
        let first = stream.next().await.unwrap().unwrap();
        match cause {
            0 => drop(screen.f.client.take()),
            1 => {
                screen
                    .f
                    .server
                    .shared
                    .panes
                    .call(
                        screen.f.secret.clone(),
                        panes::Operation::Create {
                            cwd: screen.f.path.to_str().unwrap().into(),
                            shell: "/bin/sh".into(),
                        },
                    )
                    .await
                    .unwrap();
            }
            _ => {
                screen.view.as_ref().unwrap().subscribe(&json!({"pane_ids":[],"capabilities":{"panel":true,"band":true,"actions":true,"script_html":true,"collapse":true}})).unwrap();
            }
        }
        let rejected = stream.next().await.unwrap().is_err();
        drop(stream);
        let returned = screen.f.broker().body_readers.available_permits();
        screen.finish().await;
        assert_eq!(first.len(), 16 * 1024);
        assert!(rejected, "cause {cause}");
        assert_eq!(returned, 4);
    }
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn owned_policy_commit_revokes_a_live_body_and_http_mutations_without_an_alias_reader() {
    let screen = Screen::new("script-html", &"<p>private</p>".repeat(5000)).await;
    screen.ready();
    let mut stream = screen
        .f
        .broker()
        .content(screen.f.grant(), screen.target)
        .unwrap()
        .into_body()
        .into_data_stream();
    let first = stream.next().await.unwrap().unwrap();
    let id = Id::new().unwrap();
    let change=post(&screen.f,"display-settings/change",json!({"operation_id":id,"version":screen.f.document().version,"script_html_enabled":false})).await.status();
    let result = operation(&screen.f, id, true).await;
    let rejected = stream.next().await.unwrap().is_err();
    drop(stream);
    let content = post(&screen.f, "displays/content", screen.target())
        .await
        .status();
    let action = post(
        &screen.f,
        "displays/action",
        screen.action(Id::new().unwrap()),
    )
    .await
    .status();
    screen.finish().await;
    assert_eq!(first.len(), 16 * 1024);
    assert_eq!(change, 202);
    assert_eq!(result["effect"], "applied");
    assert!(rejected);
    assert_eq!(content, 404);
    assert_eq!(action, 404);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn action_large_body_grant_is_rejected_before_an_unprovided_body_can_be_collected() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let f = Fixture::new(None).await;
    let mut socket = tokio::net::TcpStream::connect(f.server.address())
        .await
        .unwrap();
    let url = f.server.url();
    let host = url.strip_prefix("http://").unwrap();
    let headers = format!(
        "POST /api/v1/displays/action HTTP/1.1\r\nHost: {host}\r\nOrigin: {url}\r\nCookie: {}\r\nSoda-Connection-Id: {}\r\nContent-Type: application/json\r\nContent-Length: 12000\r\nConnection: close\r\n\r\n",
        cookie(&f),
        Id::new().unwrap()
    );
    socket.write_all(headers.as_bytes()).await.unwrap();
    let mut response = vec![0u8; 1024];
    let count = tokio::time::timeout(Duration::from_secs(1), socket.read(&mut response))
        .await
        .unwrap()
        .unwrap();
    response.truncate(count);
    drop(socket);
    f.finish().await;
    assert!(response.starts_with(b"HTTP/1.1 401"));
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn strict_native_http_dtos_reject_duplicate_fields_unknown_aliases_and_bad_ids_without_admission()
 {
    let screen = Screen::new("text", "private").await;
    screen.ready();
    let id = Id::new().unwrap();
    let base = screen.action(id);
    let mut statuses = Vec::new();
    let duplicate = format!(
        "{{\"operation_id\":\"{id}\",\"operation_id\":\"{id}\",\"pane_id\":\"{}\",\"id\":\"{}\",\"version\":\"{}\",\"action\":\"click\"}}",
        screen.pane,
        screen.target.id(),
        screen.target.version()
    );
    statuses.push(
        request(&screen.f, "displays/action")
            .header("content-type", "application/json")
            .body(duplicate)
            .send()
            .await
            .unwrap()
            .status(),
    );
    for (key, value) in [
        ("data", Value::Null),
        ("paneId", json!(screen.pane)),
        ("unknown", json!(0)),
        ("version", json!("00000000-0000-0000-0000-000000000000")),
        ("id", json!("AAAAAAAA-AAAA-4AAA-8AAA-AAAAAAAAAAAA")),
    ] {
        let mut input = base.clone();
        input[key] = value;
        statuses.push(post(&screen.f, "displays/action", input).await.status());
    }
    let missing = post(&screen.f, "displays/operation", json!({"operation_id":id}))
        .await
        .status();
    let reader = screen
        .f
        .broker()
        .content(screen.f.grant(), screen.target)
        .unwrap();
    drop(reader);
    screen.finish().await;
    assert!(statuses.iter().all(|status| *status == 400));
    assert_eq!(missing, 404);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn operation_results_are_bound_to_the_actual_authenticated_session_after_token_rotation() {
    use crate::auth::{Command, Reply};
    let f = Fixture::new(None).await;
    let id = Id::new().unwrap();
    let status = post(
        &f,
        "display-settings/change",
        json!({"operation_id":id,"version":f.document().version,"script_html_enabled":true}),
    )
    .await
    .status();
    let first = operation(&f, id, true).await;
    let token = match crate::runtime::auth_command(&f.server.shared.auth, Command::ResetToken)
        .await
        .unwrap()
    {
        Reply::ResetToken { token } => token,
        _ => panic!("reset"),
    };
    let secret = match crate::runtime::auth_command(&f.server.shared.auth, Command::Login { token })
        .await
        .unwrap()
    {
        Reply::Login {
            session_id: Some(secret),
        } => secret,
        _ => panic!("login"),
    };
    let client = f
        .server
        .shared
        .clients
        .register(&f.server.shared.auth, secret.clone())
        .unwrap();
    let cookie = f
        .server
        .shared
        .auth
        .cookies()
        .build_set(&secret, false)
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned();
    let response = http_client()
        .post(format!(
            "{}/api/v1/display-settings/operation",
            f.server.url()
        ))
        .header("cookie", cookie)
        .header("origin", f.server.url())
        .header("soda-connection-id", client.id().to_string())
        .json(&json!({"operation_id":id}))
        .send()
        .await
        .unwrap();
    let foreign = response.status();
    let old = post(&f, "display-settings/operation", json!({"operation_id":id}))
        .await
        .status();
    drop(client);
    f.finish().await;
    assert_eq!(status, 202);
    assert_eq!(first["status"], "succeeded");
    assert_eq!(foreign, 404);
    assert_eq!(old, 401);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn connection_action_rate_is_applied_to_http_and_failed_admission_has_no_effect() {
    let screen = Screen::new("text", "body").await;
    screen.ready();
    let mut rate = sodashitsu_display::ActionRate::new();
    rate.admit(Now::new(u64::MAX, 0).unwrap()).unwrap();
    screen
        .f
        .broker()
        .state
        .lock()
        .unwrap()
        .views
        .slots
        .get_mut(&screen.f.client.as_ref().unwrap().id())
        .unwrap()
        .actions = rate;
    let id = Id::new().unwrap();
    let status = post(&screen.f, "displays/action", screen.action(id))
        .await
        .status();
    let result = operation(&screen.f, id, false).await;
    screen.finish().await;
    assert_eq!(status, 429);
    assert_eq!(result["status"], "rejected");
    assert_eq!(result["effect"], "none");
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn old_http_body_never_rebinds_to_a_replacement_subscription_or_unsubscribe_then_resubscribe()
{
    for unsubscribe in [false, true] {
        let screen = Screen::new("text", &"private".repeat(12000)).await;
        let mut stream = screen
            .f
            .broker()
            .content(screen.f.grant(), screen.target)
            .unwrap()
            .into_body()
            .into_data_stream();
        let first = stream.next().await.unwrap().unwrap();
        let caps =
            json!({"panel":true,"band":true,"actions":true,"script_html":true,"collapse":true});
        let view = screen.view.as_ref().unwrap();
        if unsubscribe {
            view.subscribe(&json!({"pane_ids":[],"capabilities":caps}))
                .unwrap();
        }
        let replacement = view
            .subscribe(&json!({"pane_ids":[screen.pane],"capabilities":caps}))
            .unwrap();
        let rejected = stream.next().await.unwrap().is_err();
        let held = screen.f.broker().body_readers.available_permits();
        let fresh = screen
            .f
            .broker()
            .content(screen.f.grant(), screen.target)
            .unwrap();
        drop(fresh);
        drop(stream);
        let returned = screen.f.broker().body_readers.available_permits();
        let original = screen.subscription;
        screen.finish().await;
        assert_eq!(first.len(), 16 * 1024);
        assert_ne!(replacement, original);
        assert!(rejected, "unsubscribe={unsubscribe}");
        assert_eq!(held, 3);
        assert_eq!(returned, 4);
    }
}
