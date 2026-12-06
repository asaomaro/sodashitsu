use super::*;
use crate::runtime::{Config, Server, ServerHandle};
use sodashitsu_domain::{AppEdit, SessionDocument, Snapshot, Workspace, new_id};
use std::{
    fs,
    os::unix::fs::{DirBuilderExt, PermissionsExt},
    path::PathBuf,
};
use uuid::Uuid;

pub(in crate::runtime) struct Fixture {
    pub(in crate::runtime) root: PathBuf,
    pub(in crate::runtime) config: Config,
    pub(in crate::runtime) server: ServerHandle,
    pub(in crate::runtime) client: reqwest::Client,
    pub(in crate::runtime) cookie: String,
    pub(in crate::runtime) token: Secret,
    pub(in crate::runtime) workspace: Uuid,
    pub(in crate::runtime) pane: Uuid,
    pub(in crate::runtime) run: Uuid,
}
impl Fixture {
    pub(in crate::runtime) async fn new() -> Self {
        Self::build(None, None).await
    }

    pub(in crate::runtime) async fn with_shell() -> Self {
        Self::build_with_program(None, None, "/bin/sh").await
    }

    pub(in crate::runtime) async fn with_project() -> Self {
        Self::build(Some(""), None).await
    }

    pub(in crate::runtime) async fn with_nested_project() -> Self {
        Self::build(Some("project"), None).await
    }

    #[cfg(target_env = "gnu")]
    pub(in crate::runtime) async fn with_spaced_project() -> Self {
        Self::build(Some("project with spaces"), None).await
    }

    #[cfg(target_os = "linux")]
    pub(in crate::runtime) async fn with_operator_requests() -> (Self, Vec<serde_json::Value>) {
        Self::operator_requests("codex", false).await
    }

    #[cfg(target_os = "linux")]
    pub(in crate::runtime) async fn with_prompt_requests() -> (Self, Vec<serde_json::Value>) {
        Self::operator_requests("claude", false).await
    }

    #[cfg(target_os = "linux")]
    pub(in crate::runtime) async fn with_shared_origin_operator_requests()
    -> (Self, Vec<serde_json::Value>) {
        Self::operator_requests("codex", true).await
    }

    #[cfg(target_os = "linux")]
    async fn operator_requests(
        engine: &str,
        shared_origin: bool,
    ) -> (Self, Vec<serde_json::Value>) {
        let fixture = Self::build(Some("project"), Some((engine, shared_origin))).await;
        let ready = fixture.root.join("requests.json");
        let requests = tokio::time::timeout(Duration::from_secs(6), async {
            loop {
                assert!(!fixture.root.join("fixture-failed").exists());
                if let Ok(bytes) = fs::read(&ready) {
                    break serde_json::from_slice::<Vec<serde_json::Value>>(&bytes).unwrap();
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        assert_eq!(requests.len(), 2);
        assert!(requests.iter().all(|request| request["state"] == "pending"));
        (fixture, requests)
    }

    pub(in crate::runtime) async fn call_operator_fixture(
        &self,
        method: &str,
        params: serde_json::Value,
        wait: Duration,
    ) -> serde_json::Value {
        let request = self.root.join("prompt.new");
        let response = self.root.join("prompt-response.json");
        fs::write(
            &request,
            json!({"method":method, "params":params}).to_string(),
        )
        .unwrap();
        fs::rename(request, self.root.join("prompt.request")).unwrap();
        let value = tokio::time::timeout(wait, async {
            loop {
                if let Ok(value) = fs::read(&response) {
                    break serde_json::from_slice(&value).unwrap();
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap();
        fs::remove_file(response).unwrap();
        value
    }

    async fn build(project: Option<&str>, operator_engine: Option<(&str, bool)>) -> Self {
        Self::build_with_program(project, operator_engine, "/bin/cat").await
    }

    async fn build_with_program(
        project: Option<&str>,
        operator_engine: Option<(&str, bool)>,
        executable: &str,
    ) -> Self {
        let root = std::env::temp_dir().join(format!("soda-agent-http-{}", new_id().unwrap()));
        fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
        let state = root.join("state");
        fs::DirBuilder::new().mode(0o700).create(&state).unwrap();
        let program = root.join(if executable == "/bin/sh" {
            "shell"
        } else {
            "claude"
        });
        fs::copy(executable, &program).unwrap();
        let cwd = project.map_or_else(|| root.clone(), |name| root.join(name));
        fs::create_dir_all(&cwd).unwrap();
        let cwd = cwd.to_str().unwrap();
        let mut w = Workspace::single(cwd.into(), program.to_str().unwrap().into()).unwrap();
        if project.is_some() {
            w.project_dir = Some(cwd.into());
        }
        let workspace = w.id;
        let pane = w.tabs[0].panes[0].id;
        let mut snapshot = Snapshot::empty(0);
        snapshot.workspaces.push(w);
        let file = state.join("session.json");
        let mut document = SessionDocument::new(snapshot).unwrap();
        if let Some((engine, shared_origin)) = operator_engine {
            let script = root.join("operator-fixture.py");
            fs::write(
                &script,
                include_str!("../work/extension_operator_fixture.py"),
            )
            .unwrap();
            fs::write(
                std::path::Path::new(cwd).join("task.md"),
                "original operator instruction",
            )
            .unwrap();
            if shared_origin {
                fs::write(
                    std::path::Path::new(cwd).join("task-followup.md"),
                    "second request from the same pane",
                )
                .unwrap();
            }
            let mode = if shared_origin {
                "shared-origin"
            } else {
                "ordinary"
            };
            let registration = state.join("extensions.json");
            fs::write(&registration, json!({"schema_version":1,"extensions":[{
                "id":"fixture", "allow":["agent-start"],
                "execution":{"kind":"native","program":"/usr/bin/python3","args":[script,engine,mode]},
                "main_view":{"title":"Operator fixture","display":"main","requires_project":true},
            }]}).to_string()).unwrap();
            fs::set_permissions(&registration, fs::Permissions::from_mode(0o600)).unwrap();
            for _ in 0..2 {
                document = document
                    .plan_app(
                        AppEdit::Create {
                            workspace_id: workspace,
                            extension_key: "user:fixture".into(),
                            label: "App".into(),
                            cwd: "/tmp".into(),
                            shell: "/bin/sh".into(),
                        },
                        document.snapshot().saved_ms + 1,
                    )
                    .unwrap()
                    .document;
            }
        }
        fs::write(&file, document.to_json().unwrap()).unwrap();
        fs::set_permissions(file, fs::Permissions::from_mode(0o600)).unwrap();
        let config = Config {
            state_dir: state,
            listen: "127.0.0.1:0".parse().unwrap(),
            tls: None,
        };
        let mut server = Server::start(config.clone()).await.unwrap();
        let token = server.take_initial_token().unwrap();
        let _ = rustls::crypto::ring::default_provider().install_default();
        let client = reqwest::Client::builder()
            .no_proxy()
            .retry(reqwest::retry::never())
            .timeout(Duration::from_secs(6))
            .build()
            .unwrap();
        let login = client
            .post(format!("{}/api/v1/login", server.url()))
            .json(&json!({"token":token.expose()}))
            .send()
            .await
            .unwrap();
        assert_eq!(login.status(), StatusCode::OK);
        let cookie = login.headers()["set-cookie"]
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_owned();
        let started = client
            .post(format!("{}/api/v1/panes/{pane}/start", server.url()))
            .header("cookie", &cookie)
            .send()
            .await
            .unwrap();
        assert_eq!(started.status(), StatusCode::OK);
        let status: serde_json::Value = client
            .get(format!("{}/api/v1/panes/{pane}/status", server.url()))
            .header("cookie", &cookie)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let run = Uuid::parse_str(status["run_id"].as_str().unwrap()).unwrap();
        Self {
            root,
            config,
            server,
            client,
            cookie,
            token,
            workspace,
            pane,
            run,
        }
    }
    pub(in crate::runtime) fn target(&self) -> core::Request {
        core::Request::new(self.workspace, self.pane, self.run).unwrap()
    }
    pub(in crate::runtime) fn post(&self, path: &str) -> reqwest::RequestBuilder {
        self.client
            .post(format!("{}/api/v1/agents/{path}", self.server.url()))
            .header("cookie", &self.cookie)
    }
    pub(in crate::runtime) async fn observe(&self) -> core::Reply {
        let response = self
            .post("observe")
            .json(&self.target())
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()["cache-control"], "no-store");
        assert_eq!(response.headers()["content-type"], "application/json");
        let bytes = response.bytes().await.unwrap();
        assert!(bytes.len() <= limits::REPLY_BYTES);
        core::Reply::parse(&bytes).unwrap()
    }
    pub(in crate::runtime) fn secret(&self) -> Secret {
        self.server
            .shared
            .auth
            .cookies()
            .parse(Some(&self.cookie))
            .unwrap()
    }
    pub(in crate::runtime) async fn finish(self) {
        let root = self.root.clone();
        let report = self.server.shutdown().await.unwrap();
        assert!(report.complete);
        fs::remove_dir_all(root).unwrap();
    }
}
async fn fixed(response: reqwest::Response, status: StatusCode, code: &str) {
    assert_eq!(response.status(), status);
    assert_eq!(response.headers()["cache-control"], "no-store");
    let raw = response.bytes().await.unwrap();
    assert!(raw.len() < 512);
    let value: serde_json::Value = serde_json::from_slice(&raw).unwrap();
    assert_eq!(value, json!({"error":{"code":code}}));
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_cookie_and_current_owner_need_no_websocket_or_project() {
    let f = Fixture::new().await;
    assert_eq!(f.server.shared.clients.count(), 0);
    let reply = f.observe().await;
    assert_eq!(reply.status(), core::Status::Observed);
    assert_eq!(
        (
            reply.request().workspace_id(),
            reply.request().pane_id(),
            reply.request().run_id()
        ),
        (f.workspace, f.pane, f.run)
    );
    let agent = reply.agent().unwrap();
    assert_eq!(agent.kind(), core::Kind::Claude);
    assert_eq!(agent.state(), core::State::Unknown);
    let text = String::from_utf8(reply.encode().unwrap()).unwrap();
    assert!(!text.contains("pid"));
    assert!(!text.contains(f.root.to_str().unwrap()));
    assert_eq!(reply.expires_at() - reply.observed_at(), 5000);
    f.finish().await;
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn namespace_rejects_anonymous_token_cookie_and_duplicate_cookie_before_payload() {
    let f = Fixture::new().await;
    for (path, cookies) in [
        ("observe", vec![]),
        ("unknown", vec![]),
        (
            "observe",
            vec![format!("soda_rust_session={}", f.token.expose())],
        ),
        ("observe", vec![f.cookie.clone(), f.cookie.clone()]),
    ] {
        let mut request = f
            .client
            .post(format!("{}/api/v1/agents/{path}", f.server.url()))
            .body("invalid json");
        for cookie in cookies {
            request = request.header("cookie", cookie);
        }
        fixed(
            request.send().await.unwrap(),
            StatusCode::UNAUTHORIZED,
            "authentication_required",
        )
        .await;
    }
    f.finish().await;
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn route_method_media_and_header_boundaries_preserve_fixed_errors() {
    let f = Fixture::new().await;
    fixed(
        f.post("unknown").json(&json!({})).send().await.unwrap(),
        StatusCode::NOT_FOUND,
        "agent_not_found",
    )
    .await;
    let response = f
        .client
        .get(format!("{}/api/v1/agents/observe", f.server.url()))
        .header("cookie", &f.cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(response.headers()["allow"], "POST");
    fixed(
        response,
        StatusCode::METHOD_NOT_ALLOWED,
        "method_not_allowed",
    )
    .await;
    fixed(
        f.post("observe")
            .header("content-type", "text/plain")
            .body(f.target().encode().unwrap())
            .send()
            .await
            .unwrap(),
        StatusCode::BAD_REQUEST,
        "agent_invalid",
    )
    .await;
    fixed(
        f.post("observe")
            .header("content-type", "application/json")
            .header("content-type", "application/json")
            .body(f.target().encode().unwrap())
            .send()
            .await
            .unwrap(),
        StatusCode::BAD_REQUEST,
        "agent_invalid",
    )
    .await;
    fixed(
        f.post("observe")
            .header("content-type", "application/json")
            .body("")
            .send()
            .await
            .unwrap(),
        StatusCode::BAD_REQUEST,
        "agent_invalid",
    )
    .await;
    fixed(
        f.post("observe")
            .header("origin", "http://untrusted.invalid")
            .json(&f.target())
            .send()
            .await
            .unwrap(),
        StatusCode::FORBIDDEN,
        "origin_or_host_rejected",
    )
    .await;
    fixed(
        f.post("observe?path=private")
            .json(&f.target())
            .send()
            .await
            .unwrap(),
        StatusCode::FORBIDDEN,
        "origin_or_host_rejected",
    )
    .await;
    f.finish().await;
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn strict_body_rejects_duplicates_aliases_paths_pids_kinds_and_invalid_uuid_shapes() {
    let f = Fixture::new().await;
    let normal = serde_json::to_value(f.target()).unwrap();
    let mut cases = Vec::new();
    for (key, value) in [
        ("pid", json!(1)),
        ("path", json!("/private")),
        ("kind", json!("claude")),
        ("state", json!("idle")),
        ("owner", json!("untrusted")),
        ("workspaceId", json!(f.workspace)),
        ("agent_id", json!(new_id().unwrap())),
    ] {
        let mut value_body = normal.clone();
        value_body[key] = value;
        cases.push(value_body.to_string());
    }
    let mut nil = normal.clone();
    nil["run_id"] = json!(Uuid::nil());
    cases.push(nil.to_string());
    let mut same = normal.clone();
    same["run_id"] = json!(f.pane);
    cases.push(same.to_string());
    let mut upper = normal.clone();
    upper["workspace_id"] = json!("ABCDEF12-1234-4234-8234-123456789ABC");
    cases.push(upper.to_string());
    let mut numeric = normal.clone();
    numeric["workspace_id"] = json!(7);
    cases.push(numeric.to_string());
    cases.push(format!(
        "{{\"workspace_id\":\"{}\",\"workspace_id\":\"{}\",\"pane_id\":\"{}\",\"run_id\":\"{}\"}}",
        f.workspace, f.workspace, f.pane, f.run
    ));
    cases.push(format!("{normal}{{}}"));
    cases.push("null".into());
    cases.push("[]".into());
    for body in cases {
        fixed(
            f.post("observe")
                .header("content-type", "application/json")
                .body(body)
                .send()
                .await
                .unwrap(),
            StatusCode::BAD_REQUEST,
            "agent_invalid",
        )
        .await;
    }
    f.finish().await;
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn exact_body_limit_is_accepted_and_excess_is_rejected_by_actual_transport() {
    let f = Fixture::new().await;
    fixed(
        f.post("observe")
            .header("content-type", "application/json")
            .body(" ".repeat(2049))
            .send()
            .await
            .unwrap(),
        StatusCode::PAYLOAD_TOO_LARGE,
        "input_limit",
    )
    .await;
    let mut body = f.target().encode().unwrap();
    body.resize(2048, b' ');
    let response = f
        .post("observe")
        .header("content-type", "application/json")
        .body(body)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let _: core::Reply = core::Reply::parse(&response.bytes().await.unwrap()).unwrap();
    f.finish().await;
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_membership_and_run_errors_keep_agent_codes_after_sanitization() {
    let f = Fixture::new().await;
    for request in [
        core::Request::new(new_id().unwrap(), f.pane, f.run).unwrap(),
        core::Request::new(f.workspace, new_id().unwrap(), f.run).unwrap(),
    ] {
        fixed(
            f.post("observe").json(&request).send().await.unwrap(),
            StatusCode::NOT_FOUND,
            "agent_not_found",
        )
        .await;
    }
    let wrong = core::Request::new(f.workspace, f.pane, new_id().unwrap()).unwrap();
    fixed(
        f.post("observe").json(&wrong).send().await.unwrap(),
        StatusCode::CONFLICT,
        "agent_changed",
    )
    .await;
    f.finish().await;
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn real_admission_capacity_returns_agent_busy_and_recovers_without_extra_queue() {
    let f = Fixture::new().await;
    let context = &f.server.shared.agents;
    let ticket = || {
        context
            .admit(
                context
                    .bind(context.caller(f.secret()).unwrap(), f.target())
                    .unwrap(),
            )
            .unwrap()
    };
    let a = ticket();
    let b = ticket();
    let response = f.post("observe").json(&f.target()).send().await.unwrap();
    assert_eq!(response.headers()["retry-after"], "1");
    fixed(response, StatusCode::TOO_MANY_REQUESTS, "agent_busy").await;
    drop(a);
    drop(b);
    assert_eq!(f.observe().await.status(), core::Status::Observed);
    f.finish().await;
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_logout_rejects_captured_cookie_and_new_login_can_observe() {
    let mut f = Fixture::new().await;
    let old = f.cookie.clone();
    let logout = f
        .client
        .post(format!("{}/api/v1/logout", f.server.url()))
        .header("cookie", &old)
        .send()
        .await
        .unwrap();
    assert_eq!(logout.status(), StatusCode::OK);
    fixed(
        f.post("observe").json(&f.target()).send().await.unwrap(),
        StatusCode::UNAUTHORIZED,
        "authentication_required",
    )
    .await;
    let login = f
        .client
        .post(format!("{}/api/v1/login", f.server.url()))
        .json(&json!({"token":f.token.expose()}))
        .send()
        .await
        .unwrap();
    f.cookie = login.headers()["set-cookie"]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .into();
    assert_ne!(f.cookie, old);
    assert_eq!(f.observe().await.status(), core::Status::Observed);
    f.finish().await;
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn http_stop_and_restart_never_reuse_old_run_or_agent_identity() {
    let mut f = Fixture::new().await;
    let first = f.observe().await;
    let lease = f
        .server
        .shared
        .clients
        .register(&f.server.shared.auth, f.secret())
        .unwrap();
    let stopped = f
        .client
        .post(format!("{}/api/v1/panes/{}/stop", f.server.url(), f.pane))
        .header("cookie", &f.cookie)
        .header("soda-connection-id", lease.id().to_string())
        .header("soda-run-id", f.run.to_string())
        .send()
        .await
        .unwrap();
    assert_eq!(stopped.status(), StatusCode::OK);
    assert_eq!(f.observe().await.status(), core::Status::NotRunning);
    let started = f
        .client
        .post(format!("{}/api/v1/panes/{}/start", f.server.url(), f.pane))
        .header("cookie", &f.cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(started.status(), StatusCode::OK);
    fixed(
        f.post("observe").json(&f.target()).send().await.unwrap(),
        StatusCode::CONFLICT,
        "agent_changed",
    )
    .await;
    let status: serde_json::Value = f
        .client
        .get(format!("{}/api/v1/panes/{}/status", f.server.url(), f.pane))
        .header("cookie", &f.cookie)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let old = f.run;
    f.run = Uuid::parse_str(status["run_id"].as_str().unwrap()).unwrap();
    assert_ne!(f.run, old);
    let fresh = f.observe().await;
    assert_ne!(fresh.agent().unwrap().id(), first.agent().unwrap().id());
    drop(lease);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn native_server_restart_restores_saved_workspace_but_not_live_run_or_agent() {
    let mut f = Fixture::new().await;
    let first = f.observe().await;
    let old = f.target();
    assert!(f.server.shutdown().await.unwrap().complete);
    f.server = Server::start(f.config.clone()).await.unwrap();
    assert!(f.server.take_initial_token().is_none());
    fixed(
        f.post("observe").json(&old).send().await.unwrap(),
        StatusCode::CONFLICT,
        "agent_changed",
    )
    .await;
    let started = f
        .client
        .post(format!("{}/api/v1/panes/{}/start", f.server.url(), f.pane))
        .header("cookie", &f.cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(started.status(), StatusCode::OK);
    let status: serde_json::Value = f
        .client
        .get(format!("{}/api/v1/panes/{}/status", f.server.url(), f.pane))
        .header("cookie", &f.cookie)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    f.run = Uuid::parse_str(status["run_id"].as_str().unwrap()).unwrap();
    assert_ne!(f.run, old.run_id());
    assert_ne!(
        f.observe().await.agent().unwrap().id(),
        first.agent().unwrap().id()
    );
    f.finish().await;
}
