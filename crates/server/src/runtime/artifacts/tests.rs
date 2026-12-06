use super::*;
use crate::{
    auth::{AuthService, Command, Reply, Secret},
    runtime::{auth_command, extensions::ScreenPorts, lifecycle::ClientLease},
};
use sodashitsu_domain::{AppEdit, SessionDocument, Snapshot, Workspace};
use sodashitsu_extension_host::controller::{
    Controller, Options,
    ports::{Features, Ports},
};
use std::{
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};
pub(super) struct Gate {
    pub entered: tokio::sync::Notify,
    pub release: tokio::sync::Notify,
    pub arrivals: std::sync::atomic::AtomicUsize,
}
impl Gate {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            entered: tokio::sync::Notify::new(),
            release: tokio::sync::Notify::new(),
            arrivals: std::sync::atomic::AtomicUsize::new(0),
        })
    }
}
struct TestClock(AtomicU64);
impl Clock for TestClock {
    fn monotonic_ms(&self) -> u64 {
        self.0.load(Ordering::Acquire)
    }
    fn utc_ms(&self) -> u64 {
        10_000 + self.monotonic_ms()
    }
}
struct Capture {
    ports: ScreenPorts,
    send: mpsc::Sender<RunContext>,
}
impl Ports for Capture {
    fn features(&self, c: &RunContext) -> std::result::Result<Features, BusinessError> {
        let features = self.ports.features(c)?;
        let _ = self.send.try_send(c.clone());
        Ok(features)
    }
    fn handle<'a>(
        &'a self,
        c: &'a RunContext,
        r: &'a sodashitsu_extension_host::request::Request,
    ) -> sodashitsu_extension_host::controller::ports::HandlerFuture<'a> {
        self.ports.handle(c, r)
    }
    fn stopped(&self, c: &RunContext) {
        self.ports.stopped(c);
    }
    fn is_screen(&self, c: &str) -> bool {
        self.ports.is_screen(c)
    }
}
struct Fixture {
    path: PathBuf,
    files: Arc<StateFiles>,
    clients: Arc<Clients>,
    source: Source,
    displays: Arc<displays::Broker>,
    broker: Arc<Broker>,
    controller: Controller,
    auth: AuthService,
    lease: ClientLease,
    _secret: Secret,
    clock: Arc<TestClock>,
    contexts: Vec<RunContext>,
    disk: Arc<SessionDocument>,
    pane: Uuid,
    instance: Uuid,
}
impl Fixture {
    async fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "soda-artifact-runtime-{}",
            sodashitsu_domain::new_id().unwrap()
        ));
        std::fs::create_dir(&path).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
        let entries:Vec<_>=(0..3).map(|n|json!({"id":format!("fixture{n}"),"allow":if n<2 {vec!["script-html"]}else{vec![]},"execution":{"kind":"native","program":"/bin/sleep","args":["60"]},"main_view":{"title":"Artifact fixture","display":"main","requires_project":true},"views":[{"id":"details","title":"Details","placements":["right"],"targets":["tab","pane"],"requires_project":true}]})).collect();
        let config = path.join("extensions.json");
        std::fs::write(
            &config,
            json!({"schema_version":1,"extensions":entries}).to_string(),
        )
        .unwrap();
        std::fs::set_permissions(config, std::fs::Permissions::from_mode(0o600)).unwrap();
        let clients = Clients::new();
        let (files, existing) = StateFiles::open(path.clone(), clients.clone())
            .await
            .unwrap();
        let disk = files.initialize_domain(existing).await.unwrap();
        let auth = AuthService::start(
            files.clone(),
            crate::auth::Options::default(),
            clients.clone(),
        )
        .unwrap();
        auth_command(&auth, Command::Initialize).await.unwrap();
        let Reply::TokenIssue {
            token: Some(token), ..
        } = auth_command(&auth, Command::EnsureToken).await.unwrap()
        else {
            panic!("private token")
        };
        let Reply::Login {
            session_id: Some(secret),
        } = auth_command(&auth, Command::Login { token }).await.unwrap()
        else {
            panic!("private login")
        };
        let lease = clients.register(&auth, secret.clone()).unwrap();
        let mut workspace =
            Workspace::single(path.to_str().unwrap().into(), "/bin/sh".into()).unwrap();
        workspace.project_dir = Some(path.to_str().unwrap().into());
        let mut snapshot = Snapshot::empty(0);
        snapshot.workspaces.push(workspace);
        let source = Source::new(Arc::new(SessionDocument::new(snapshot).unwrap()));
        let clock = Arc::new(TestClock(AtomicU64::new(0)));
        let displays =
            displays::Broker::new(source.clone(), clients.clone(), clock.clone()).unwrap();
        displays
            .start_preferences(
                files.clone(),
                displays::settings::load(files.clone()).await.unwrap(),
            )
            .unwrap();
        let broker = Broker::new(
            source.clone(),
            clients.clone(),
            displays.clone(),
            clock.clone(),
            files.clone(),
        )
        .unwrap();
        let (send, mut receive) = mpsc::channel(8);
        let ports = ScreenPorts::new(clients.clone(), displays.clone(), None)
            .unwrap()
            .with_artifacts(broker.clone());
        let mut options = Options::new(path.clone(), path.clone(), path.clone());
        options.clock = clock.clone();
        options
            .base_env
            .insert("HOME".into(), path.clone().into_os_string());
        let controller =
            Controller::with_ports(options, Arc::new(Capture { ports, send })).unwrap();
        source.bind_scope(controller.link()).unwrap();
        displays.bind(controller.link()).unwrap();
        controller.start().await.unwrap();
        let mut contexts = Vec::<RunContext>::new();
        tokio::time::timeout(Duration::from_secs(5), async {
            while contexts.len() < 3 {
                let c = receive.recv().await.unwrap();
                if !contexts.iter().any(|v| v.id == c.id) {
                    contexts.push(c);
                }
            }
        })
        .await
        .unwrap();
        contexts.sort_by(|a, b| a.id.cmp(&b.id));
        let document = source.current().unwrap();
        let workspace = document.snapshot().workspaces[0].id;
        let change = document
            .plan_app(
                AppEdit::Create {
                    workspace_id: workspace,
                    extension_key: contexts[0].app_declarations().key().into(),
                    label: "App".into(),
                    cwd: "/tmp".into(),
                    shell: "/bin/sh".into(),
                },
                1,
            )
            .unwrap();
        let pane = change.added[0].id;
        let instance = match &change.added[0].content {
            sodashitsu_domain::PaneContent::App { binding } => binding.id,
            _ => panic!("app"),
        };
        source
            .publish_fixture(&document, Arc::new(change.document), &clients)
            .unwrap();
        let f = Self {
            path,
            files,
            clients,
            source,
            displays,
            broker,
            controller,
            auth,
            lease,
            _secret: secret,
            clock,
            contexts,
            disk,
            pane,
            instance,
        };
        f.enabled(true).await;
        f
    }
    async fn enabled(&self, enabled: bool) {
        let grant = self.lease.grant(&self.auth).unwrap();
        let current = self.displays.read_preferences(&grant).unwrap();
        let mut ticket = self
            .displays
            .change_preferences(
                grant,
                displays::settings::Change {
                    version: current.version,
                    script_html_enabled: enabled,
                },
            )
            .unwrap();
        assert!(
            matches!(ticket.wait().await,displays::settings::Progress::Finished(report)if report.error.is_none())
        );
    }
    fn input(&self) -> Open {
        let path = self.path.join("artifact.html");
        if !path.exists() {
            std::fs::write(&path, b"<h1>private artifact</h1>").unwrap();
        }
        let m = std::fs::metadata(path).unwrap();
        let stamp = sodashitsu_artifacts::Stamp::new(
            m.len(),
            m.dev(),
            m.ino(),
            m.mtime(),
            m.mtime_nsec() as u32,
        )
        .unwrap();
        Open::from_value(json!({"pane_id":self.pane,"instance_id":self.instance,"path":"artifact.html","kind":"html","stamp":stamp})).unwrap()
    }
    async fn open(&self) -> Result<Value> {
        self.broker.open(&self.contexts[0], self.input()).await
    }
    fn token(value: &Value) -> Token {
        Token::parse(value["token"].as_str().unwrap()).unwrap()
    }
    fn entries(&self) -> usize {
        self.broker.state.lock().unwrap().entries.len()
    }
    fn publish(&self, document: SessionDocument) {
        let expected = self.source.current().unwrap();
        self.source
            .publish_fixture(&expected, Arc::new(document), &self.clients)
            .unwrap();
    }
    async fn finish(self) {
        self.finish_private(false).await;
    }
    async fn finish_private(self, keep: bool) {
        self.clients.stop();
        assert!(self.controller.stop().await.complete);
        self.broker.shutdown().await.unwrap();
        self.displays.wait_stopped().await.unwrap();
        drop(self.lease);
        auth_command(&self.auth, Command::Shutdown).await.unwrap();
        self.auth.wait_stopped().await.unwrap();
        while self.files.in_flight() != 0 {
            tokio::task::yield_now().await;
        }
        drop(self.controller);
        drop(self.broker);
        drop(self.displays);
        drop(self.source);
        drop(self.auth);
        drop(self.files);
        if !keep {
            std::fs::remove_dir_all(self.path).unwrap();
        }
    }
}
async fn wait_for(mut condition: impl FnMut() -> bool) {
    tokio::time::timeout(Duration::from_secs(3), async {
        while !condition() {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn actual_run_binding_and_selected_file_open_with_owner_only_close() {
    let f = Fixture::new().await;
    let result = f.open().await.unwrap();
    assert_eq!(result["expires_in_ms"], limits::TTL_MS);
    let token = Fixture::token(&result);
    assert_eq!(result["path"], token.path());
    assert_eq!(f.entries(), 1);
    {
        let state = f.broker.state.lock().unwrap();
        let entry = state.entries.get(&token).unwrap();
        assert_eq!(entry.kind, sodashitsu_artifacts::Kind::Html);
        assert_eq!(entry.file.stamp(), f.input().stamp());
    }
    f.broker.close(&f.contexts[1], &token).unwrap();
    assert_eq!(f.entries(), 1);
    f.broker.close(&f.contexts[0], &token).unwrap();
    assert_eq!(f.entries(), 0);
    f.broker.close(&f.contexts[0], &token).unwrap();
    f.finish().await;
}
#[tokio::test]
async fn wrong_owner_instance_terminal_and_missing_project_never_issue_a_reference() {
    let f = Fixture::new().await;
    assert!(f.broker.open(&f.contexts[1], f.input()).await.is_err());
    let mut value = serde_json::to_value(f.input()).unwrap();
    value["instance_id"] = json!(sodashitsu_domain::new_id().unwrap());
    assert!(
        f.broker
            .open(&f.contexts[0], Open::from_value(value).unwrap())
            .await
            .is_err()
    );
    let mut value = serde_json::to_value(f.input()).unwrap();
    value["pane_id"] =
        json!(f.source.current().unwrap().snapshot().workspaces[0].tabs[0].panes[0].id);
    assert!(
        f.broker
            .open(&f.contexts[0], Open::from_value(value).unwrap())
            .await
            .is_err()
    );
    let mut snapshot = f.source.current().unwrap().snapshot().clone();
    snapshot.workspaces[0].project_dir = None;
    f.publish(SessionDocument::new(snapshot).unwrap());
    assert!(f.open().await.is_err());
    assert_eq!(f.entries(), 0);
    f.finish().await;
}
#[tokio::test]
async fn global_script_off_rejects_new_opens_and_reclaims_current_entries() {
    let f = Fixture::new().await;
    let value = f.open().await.unwrap();
    let token = Fixture::token(&value);
    f.enabled(false).await;
    assert!(f.open().await.is_err());
    // Cleanup remains available after the policy is disabled.
    f.broker.close(&f.contexts[0], &token).unwrap();
    wait_for(|| f.entries() == 0).await;
    f.finish().await;
}
#[tokio::test]
async fn expiry_and_current_project_change_invalidate_without_rebinding() {
    let f = Fixture::new().await;
    let _ = f.open().await.unwrap();
    f.clock.0.store(limits::TTL_MS, Ordering::Release);
    f.broker.sweep().unwrap();
    assert_eq!(f.entries(), 0);
    let _ = f.open().await.unwrap();
    let new = f.path.join("other");
    std::fs::create_dir(&new).unwrap();
    let mut snapshot = f.source.current().unwrap().snapshot().clone();
    snapshot.workspaces[0].project_dir = Some(new.to_str().unwrap().into());
    f.publish(SessionDocument::new(snapshot).unwrap());
    wait_for(|| f.entries() == 0).await;
    f.finish().await;
}
#[tokio::test]
async fn run_quota_and_rate_are_non_destructive_and_owner_close_releases_entries() {
    let f = Fixture::new().await;
    let mut tokens = Vec::new();
    for _ in 0..limits::RUN_ENTRIES {
        tokens.push(Fixture::token(&f.open().await.unwrap()));
    }
    assert_eq!(f.open().await, Err(Error::Busy));
    assert_eq!(f.entries(), 8);
    f.broker.close(&f.contexts[0], &tokens[0]).unwrap();
    let nine = Fixture::token(&f.open().await.unwrap());
    f.broker.close(&f.contexts[0], &nine).unwrap();
    let ten = Fixture::token(&f.open().await.unwrap());
    f.broker.close(&f.contexts[0], &ten).unwrap();
    assert_eq!(f.open().await, Err(Error::Busy));
    assert_eq!(f.entries(), 7);
    f.clock.0.store(1000, Ordering::Release);
    assert!(f.open().await.is_ok());
    f.finish().await;
}
#[tokio::test]
async fn caller_drop_after_real_file_open_cannot_publish_a_late_reference() {
    let f = Fixture::new().await;
    let gate = Gate::new();
    *f.broker.gate.lock().unwrap() = Some(gate.clone());
    let broker = f.broker.clone();
    let context = f.contexts[0].clone();
    let input = f.input();
    let caller = tokio::spawn(async move { broker.open(&context, input).await });
    gate.entered.notified().await;
    caller.abort();
    assert!(caller.await.unwrap_err().is_cancelled());
    assert_eq!(f.broker.state.lock().unwrap().pending.len(), 1);
    gate.release.notify_one();
    wait_for(|| f.broker.state.lock().unwrap().pending.is_empty()).await;
    assert_eq!(f.entries(), 0);
    f.finish().await;
}
#[tokio::test]
async fn final_admission_rechecks_source_after_real_file_open() {
    let f = Fixture::new().await;
    let gate = Gate::new();
    *f.broker.gate.lock().unwrap() = Some(gate.clone());
    let broker = f.broker.clone();
    let context = f.contexts[0].clone();
    let input = f.input();
    let caller = tokio::spawn(async move { broker.open(&context, input).await });
    gate.entered.notified().await;
    let mut snapshot = f.source.current().unwrap().snapshot().clone();
    snapshot.workspaces[0].project_dir = None;
    f.publish(SessionDocument::new(snapshot).unwrap());
    gate.release.notify_one();
    assert!(caller.await.unwrap().is_err());
    assert_eq!(f.entries(), 0);
    f.finish().await;
}
#[tokio::test]
async fn stopped_actual_authority_cannot_reopen_or_keep_a_reference() {
    let f = Fixture::new().await;
    let _ = f.open().await.unwrap();
    assert!(f.controller.stop().await.complete);
    wait_for(|| f.entries() == 0).await;
    assert!(f.open().await.is_err());
    f.finish().await;
}

#[tokio::test]
async fn a_valid_binding_without_actual_script_allow_still_cannot_open() {
    let f = Fixture::new().await;
    let current = f.source.current().unwrap();
    let context = &f.contexts[2];
    let change = current
        .plan_app(
            AppEdit::Create {
                workspace_id: current.snapshot().workspaces[0].id,
                extension_key: context.app_declarations().key().into(),
                label: "App".into(),
                cwd: "/tmp".into(),
                shell: "/bin/sh".into(),
            },
            2,
        )
        .unwrap();
    let pane = &change.added[0];
    let instance = match &pane.content {
        sodashitsu_domain::PaneContent::App { binding } => binding.id,
        _ => panic!("app"),
    };
    let mut input = serde_json::to_value(f.input()).unwrap();
    input["pane_id"] = json!(pane.id);
    input["instance_id"] = json!(instance);
    f.publish(change.document);
    assert_eq!(
        f.broker
            .open(context, Open::from_value(input).unwrap())
            .await,
        Err(Error::Unauthorized)
    );
    assert_eq!(f.entries(), 0);
    f.finish().await;
}
#[tokio::test]
async fn additional_view_uses_its_actual_instance_and_loses_access_after_removal() {
    let f = Fixture::new().await;
    let current = f.source.current().unwrap();
    let workspace = &current.snapshot().workspaces[0];
    let tab = &workspace.tabs[0];
    let terminal = tab.panes[0].id;
    let change = current
        .plan_app(
            AppEdit::AddView {
                tab_id: tab.id,
                pane_id: terminal,
                extension_key: f.contexts[0].app_declarations().key().into(),
                view_id: "details".into(),
                target: sodashitsu_domain::ViewTarget::Pane,
                placement: sodashitsu_domain::ViewPlacement::Right,
            },
            2,
        )
        .unwrap();
    let view = change.document.snapshot().workspaces[0].tabs[0].views[0].id;
    f.publish(change.document);
    let mut input = serde_json::to_value(f.input()).unwrap();
    input["pane_id"] = json!(terminal);
    input["instance_id"] = json!(view);
    let _ = f
        .broker
        .open(&f.contexts[0], Open::from_value(input).unwrap())
        .await
        .unwrap();
    assert_eq!(f.entries(), 1);
    let current = f.source.current().unwrap();
    let change = current
        .plan_app(AppEdit::RemoveView { instance_id: view }, 3)
        .unwrap();
    f.publish(change.document);
    wait_for(|| f.entries() == 0).await;
    f.finish().await;
}

#[tokio::test]
async fn four_open_reservations_bound_accepted_work_before_file_publication() {
    let f = Fixture::new().await;
    let gate = Gate::new();
    *f.broker.gate.lock().unwrap() = Some(gate.clone());
    let mut calls = Vec::new();
    for _ in 0..limits::OPEN_ACTIVE {
        let broker = f.broker.clone();
        let context = f.contexts[0].clone();
        let input = f.input();
        calls.push(tokio::spawn(
            async move { broker.open(&context, input).await },
        ));
    }
    wait_for(|| gate.arrivals.load(Ordering::Acquire) == limits::OPEN_ACTIVE).await;
    assert_eq!(f.broker.state.lock().unwrap().pending.len(), 4);
    assert_eq!(f.open().await, Err(Error::Busy));
    assert_eq!(f.entries(), 0);
    gate.release.notify_waiters();
    for call in calls {
        call.await.unwrap().unwrap();
    }
    assert_eq!(f.entries(), 4);
    assert_eq!(f.broker.state.lock().unwrap().pending.len(), 0);
    f.finish().await;
}
#[tokio::test]
async fn real_connected_ports_advertise_only_their_current_artifact_provider() {
    let f = Fixture::new().await;
    let base = ScreenPorts::new(f.clients.clone(), f.displays.clone(), None).unwrap();
    let features = base.features(&f.contexts[0]).unwrap();
    assert!(!features.methods.iter().any(|m| m.starts_with("artifact.")));
    let connected = base.with_artifacts(f.broker.clone());
    let features = connected.features(&f.contexts[0]).unwrap();
    assert!(features.methods.contains(&"artifact.open".into()));
    assert!(features.methods.contains(&"artifact.close".into()));
    let request = sodashitsu_extension_host::request::parse_request(
        r#"{"id":1,"method":"artifact.open","params":{}}"#,
    )
    .unwrap();
    assert_eq!(
        connected
            .handle(&f.contexts[0], &request)
            .await
            .unwrap_err()
            .code,
        "invalid_params"
    );
    f.finish().await;
}

#[tokio::test]
async fn project_round_trip_before_sweep_never_revalidates_an_old_target() {
    let f = Fixture::new().await;
    let value = f.open().await.unwrap();
    let token = Fixture::token(&value);
    let target = f.broker.state.lock().unwrap().entries[&token]
        .target
        .clone();
    let before = f.source.current().unwrap().snapshot().clone();
    let mut changed = before.clone();
    changed.workspaces[0].project_dir = None;
    f.publish(SessionDocument::new(changed).unwrap());
    f.publish(SessionDocument::new(before).unwrap());
    let result = f.broker.with_target(&target, |_| Ok(()));
    f.finish().await;
    assert!(
        result.is_err(),
        "a coalesced project round trip must retain its revocation history"
    );
}
#[tokio::test]
async fn script_round_trip_never_revalidates_an_old_target() {
    let f = Fixture::new().await;
    let value = f.open().await.unwrap();
    let token = Fixture::token(&value);
    let target = f.broker.state.lock().unwrap().entries[&token]
        .target
        .clone();
    f.enabled(false).await;
    f.enabled(true).await;
    let result = f.broker.with_target(&target, |_| Ok(()));
    f.finish().await;
    assert!(
        result.is_err(),
        "current script true must not revive a target admitted before disable"
    );
}
#[tokio::test]
async fn project_round_trip_while_file_is_open_cannot_publish_a_late_reference() {
    let f = Fixture::new().await;
    let gate = Gate::new();
    *f.broker.gate.lock().unwrap() = Some(gate.clone());
    let broker = f.broker.clone();
    let context = f.contexts[0].clone();
    let input = f.input();
    let caller = tokio::spawn(async move { broker.open(&context, input).await });
    gate.entered.notified().await;
    let before = f.source.current().unwrap().snapshot().clone();
    let mut changed = before.clone();
    changed.workspaces[0].project_dir = None;
    f.publish(SessionDocument::new(changed).unwrap());
    f.publish(SessionDocument::new(before).unwrap());
    gate.release.notify_one();
    let result = caller.await.unwrap();
    f.finish().await;
    assert!(
        result.is_err(),
        "the pending open must retain the intermediate project revocation"
    );
}

#[tokio::test]
async fn unrelated_labels_and_saved_focus_do_not_expire_the_ownership_generation() {
    let f = Fixture::new().await;
    let value = f.open().await.unwrap();
    let token = Fixture::token(&value);
    let target = f.broker.state.lock().unwrap().entries[&token]
        .target
        .clone();
    let mut snapshot = f.source.current().unwrap().snapshot().clone();
    snapshot.workspaces[0].label = "new label".into();
    snapshot.saved_ms += 1;
    let workspace = &mut snapshot.workspaces[0];
    let tab = &workspace.tabs[0];
    workspace.active_tab_id = tab.id;
    snapshot.focus = Some(sodashitsu_domain::Focus {
        workspace_id: workspace.id,
        tab_id: tab.id,
        pane_id: tab.panes[0].id,
    });
    f.publish(SessionDocument::new(snapshot).unwrap());
    assert!(f.broker.with_target(&target, |_| Ok(())).is_ok());
    f.finish().await;
}

#[tokio::test]
async fn get_body_and_head_validate_metadata_without_holding_stream_fds() {
    let f = Fixture::new().await;
    let value = f.open().await.unwrap();
    let token = Fixture::token(&value);
    let response = f.broker.head(token.clone()).await.unwrap().response(true);
    assert_eq!(
        response.headers()[axum::http::header::CONTENT_LENGTH],
        f.input().stamp().size().to_string()
    );
    assert!(
        axum::body::to_bytes(response.into_body(), 1)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(f.broker.state.lock().unwrap().streams.is_empty());
    let response = f.broker.head(token).await.unwrap().response(false);
    assert_eq!(
        response.headers()[axum::http::header::CONTENT_TYPE],
        "text/html; charset=utf-8"
    );
    let bytes = axum::body::to_bytes(response.into_body(), 1024)
        .await
        .unwrap();
    assert_eq!(bytes.as_ref(), b"<h1>private artifact</h1>");
    assert!(f.broker.state.lock().unwrap().streams.is_empty());
    f.finish().await;
}
#[tokio::test]
async fn async_head_stat_rechecks_script_revocation_before_headers() {
    let f = Fixture::new().await;
    let token = Fixture::token(&f.open().await.unwrap());
    let gate = Gate::new();
    *f.broker.head_gate.lock().unwrap() = Some(gate.clone());
    let broker = f.broker.clone();
    let caller = tokio::spawn(async move { broker.head(token).await });
    gate.entered.notified().await;
    f.enabled(false).await;
    gate.release.notify_one();
    assert!(caller.await.unwrap().is_err());
    assert!(f.broker.state.lock().unwrap().streams.is_empty());
    f.finish().await;
}
#[tokio::test]
async fn four_streams_are_bounded_and_body_drop_or_idle_expiry_returns_the_slot() {
    let f = Fixture::new().await;
    let token = Fixture::token(&f.open().await.unwrap());
    let mut bodies = Vec::new();
    for _ in 0..limits::STREAM_ACTIVE {
        bodies.push(f.broker.head(token.clone()).await.unwrap().response(false));
    }
    assert!(matches!(
        f.broker.head(token.clone()).await,
        Err(Error::Busy)
    ));
    assert_eq!(f.broker.state.lock().unwrap().streams.len(), 4);
    drop(bodies.pop());
    assert_eq!(f.broker.state.lock().unwrap().streams.len(), 3);
    f.clock.0.store(limits::IO_TIMEOUT_MS, Ordering::Release);
    f.broker.sweep().unwrap();
    assert!(f.broker.state.lock().unwrap().streams.is_empty());
    assert!(
        axum::body::to_bytes(bodies.pop().unwrap().into_body(), 1024)
            .await
            .is_err()
    );
    drop(bodies);
    assert!(f.broker.head(token).await.is_ok());
    f.finish().await;
}
#[tokio::test]
async fn changing_or_closing_a_selected_file_terminates_existing_bodies() {
    let f = Fixture::new().await;
    let token = Fixture::token(&f.open().await.unwrap());
    let body = f
        .broker
        .head(token.clone())
        .await
        .unwrap()
        .response(false)
        .into_body();
    std::fs::write(f.path.join("artifact.html"), "changed").unwrap();
    assert!(axum::body::to_bytes(body, 1024).await.is_err());
    assert_eq!(f.entries(), 0);
    assert!(matches!(f.broker.head(token).await, Err(Error::NotFound)));
    let token = Fixture::token(&f.open().await.unwrap());
    let body = f
        .broker
        .head(token.clone())
        .await
        .unwrap()
        .response(false)
        .into_body();
    f.broker.close(&f.contexts[0], &token).unwrap();
    assert!(axum::body::to_bytes(body, 1024).await.is_err());
    assert!(f.broker.state.lock().unwrap().streams.is_empty());
    f.finish().await;
}
#[tokio::test]
async fn real_native_http_bearer_get_head_namespace_and_changed_file() {
    let f = Fixture::new().await;
    let path = f.path.clone();
    let key = f.contexts[0].app_declarations().key().to_owned();
    let input = f.input();
    // Normal current Rust save/restart only. No Node state/credential conversion.
    assert_eq!(
        f.files
            .save_domain(f.disk.clone(), f.source.current().unwrap())
            .await
            .unwrap()
            .result,
        Ok(())
    );
    f.finish_private(true).await;
    let mut server = crate::runtime::Server::start(crate::runtime::Config {
        state_dir: path.clone(),
        listen: "127.0.0.1:0".parse().unwrap(),
        tls: None,
    })
    .await
    .unwrap();
    let _ = server.take_initial_token();
    wait_for(|| server.shared.apps.context_fixture(&key).is_some()).await;
    let context = server.shared.apps.context_fixture(&key).unwrap();
    let broker = server.shared.artifacts.as_ref().unwrap();
    let opened = broker.open(&context, input).await.unwrap();
    let url = format!("{}{}", server.url(), opened["path"].as_str().unwrap());
    let _ = rustls::crypto::ring::default_provider().install_default();
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(8))
        .build()
        .unwrap();
    let head = client.head(&url).send().await.unwrap();
    assert_eq!(head.status(), 200);
    assert_eq!(head.headers()["content-type"], "text/html; charset=utf-8");
    assert_eq!(head.headers()["cache-control"], "no-store");
    assert_eq!(head.headers()["referrer-policy"], "no-referrer");
    assert_eq!(head.headers()["x-content-type-options"], "nosniff");
    assert!(head.headers().get("x-frame-options").is_none());
    let csp = head.headers()["content-security-policy"].to_str().unwrap();
    for directive in [
        "sandbox allow-scripts",
        "default-src 'none'",
        "connect-src 'none'",
        "frame-src 'none'",
        "worker-src 'none'",
        "object-src 'none'",
        "form-action 'none'",
    ] {
        assert!(
            csp.split(';')
                .map(str::trim)
                .any(|value| value == directive)
        );
    }
    assert!(
        !csp.contains("allow-same-origin")
            && !csp.contains("unsafe-eval")
            && !csp.contains("frame-ancestors")
    );
    assert!(
        head.headers()["permissions-policy"]
            .to_str()
            .unwrap()
            .contains("clipboard-read=()")
    );
    assert!(head.bytes().await.unwrap().is_empty());
    let get = client.get(&url).send().await.unwrap();
    assert_eq!(get.status(), 200);
    assert_eq!(
        get.bytes().await.unwrap().as_ref(),
        b"<h1>private artifact</h1>"
    );
    let post = client.post(&url).body("ignored").send().await.unwrap();
    assert_eq!(post.status(), 405);
    assert_eq!(post.headers()["allow"], "GET, HEAD");
    assert!(
        post.headers()["content-security-policy"]
            .to_str()
            .unwrap()
            .contains("sandbox allow-scripts")
    );
    assert_eq!(post.headers()["referrer-policy"], "no-referrer");
    let script = client
        .get(format!("{}/display/script.html", server.url()))
        .send()
        .await
        .unwrap();
    let csp = script.headers()["content-security-policy"]
        .to_str()
        .unwrap();
    let allowed = format!("frame-src {}/display-artifacts/", server.url());
    assert_eq!(
        csp.split(';')
            .map(str::trim)
            .find(|part| part.starts_with("frame-src ")),
        Some(allowed.as_str())
    );
    let main = client.get(server.url()).send().await.unwrap();
    assert!(
        main.headers()["content-security-policy"]
            .to_str()
            .unwrap()
            .contains("frame-ancestors 'none'")
    );
    for suffix in ["/extra", "?x=1"] {
        let response = client.get(format!("{url}{suffix}")).send().await.unwrap();
        assert!(matches!(response.status().as_u16(), 403 | 404));
    }
    let bad = client
        .get(&url)
        .header("origin", "null")
        .send()
        .await
        .unwrap();
    assert_eq!(bad.status(), 403);
    let raw = opened["token"].as_str().unwrap();
    let encoded = format!(
        "{}/display-artifacts/%{:02X}{}",
        server.url(),
        raw.as_bytes()[0],
        &raw[1..]
    );
    assert_eq!(client.get(encoded).send().await.unwrap().status(), 404);
    assert_eq!(
        client
            .get(format!(
                "{}/display-artifacts/{}",
                server.url(),
                "A".repeat(64)
            ))
            .send()
            .await
            .unwrap()
            .status(),
        404
    );
    let bad = client
        .get(&url)
        .header("host", "invalid.example")
        .send()
        .await
        .unwrap();
    assert_eq!(bad.status(), 403);
    std::fs::write(path.join("artifact.html"), "different").unwrap();
    assert_eq!(client.get(&url).send().await.unwrap().status(), 409);
    assert_eq!(client.get(&url).send().await.unwrap().status(), 404);
    assert!(server.shutdown().await.unwrap().complete);
    std::fs::remove_dir_all(path).unwrap();
}

#[tokio::test]
async fn large_file_is_read_in_bounded_chunks_with_an_absolute_stream_lifetime() {
    use futures_util::StreamExt;
    let f = Fixture::new().await;
    let bytes: Vec<_> = (0..5 * 1024 * 1024 + 19).map(|i| (i % 251) as u8).collect();
    std::fs::write(f.path.join("artifact.html"), &bytes).unwrap();
    let token = Fixture::token(&f.open().await.unwrap());
    let response = f.broker.head(token.clone()).await.unwrap().response(false);
    let mut stream = response.into_body().into_data_stream();
    let mut offset = 0;
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.unwrap();
        assert!(chunk.len() <= limits::CHUNK_BYTES);
        assert_eq!(chunk.as_ref(), &bytes[offset..offset + chunk.len()]);
        offset += chunk.len();
    }
    assert_eq!(offset, bytes.len());
    drop(stream);
    let mut stream = f
        .broker
        .head(token)
        .await
        .unwrap()
        .response(false)
        .into_body()
        .into_data_stream();
    for step in 1..=4 {
        f.clock.0.store(step * 3000, Ordering::Release);
        assert!(stream.next().await.unwrap().is_ok());
    }
    f.clock
        .0
        .store(limits::STREAM_TIMEOUT_MS, Ordering::Release);
    assert!(stream.next().await.unwrap().is_err());
    drop(stream);
    f.finish().await;
}
#[tokio::test]
async fn final_chunk_admission_discards_bytes_after_a_project_round_trip() {
    use futures_util::StreamExt;
    let f = Fixture::new().await;
    let token = Fixture::token(&f.open().await.unwrap());
    let mut stream = f
        .broker
        .head(token)
        .await
        .unwrap()
        .response(false)
        .into_body()
        .into_data_stream();
    let gate = Gate::new();
    *f.broker.read_gate.lock().unwrap() = Some(gate.clone());
    let reader = tokio::spawn(async move { stream.next().await });
    gate.entered.notified().await;
    let before = f.source.current().unwrap().snapshot().clone();
    let mut changed = before.clone();
    changed.workspaces[0].project_dir = None;
    f.publish(SessionDocument::new(changed).unwrap());
    f.publish(SessionDocument::new(before).unwrap());
    gate.release.notify_one();
    assert!(reader.await.unwrap().unwrap().is_err());
    assert!(f.broker.state.lock().unwrap().streams.is_empty());
    f.finish().await;
}
