use super::*;
use crate::{
    auth::{Command, Reply},
    runtime::{
        Config, Server, ServerHandle, auth_command, lifecycle::ClientLease, panes::Operation,
    },
};
use std::{os::unix::fs::DirBuilderExt, path::PathBuf, time::Duration};
struct Fixture {
    server: ServerHandle,
    path: PathBuf,
    secret: Secret,
    lease: ClientLease,
    workspace: Id,
    pane: Id,
}
impl Fixture {
    async fn new(project: bool) -> Self {
        let path = std::env::temp_dir().join(format!("soda-app-change-{}", Id::new().unwrap()));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&path)
            .unwrap();
        super::super::tests::registration(&path, "App control", project);
        let mut server = Server::start(Config {
            state_dir: path.clone(),
            listen: "127.0.0.1:0".parse().unwrap(),
            tls: None,
        })
        .await
        .unwrap();
        let token = server.take_initial_token().unwrap();
        let Reply::Login {
            session_id: Some(secret),
        } = auth_command(&server.shared.auth, Command::Login { token })
            .await
            .unwrap()
        else {
            panic!("login")
        };
        let value = server
            .shared
            .panes
            .call(
                secret.clone(),
                Operation::Create {
                    cwd: path.to_str().unwrap().into(),
                    shell: "/bin/cat".into(),
                },
            )
            .await
            .unwrap();
        let workspace = Id::parse(value["workspace_id"].as_str().unwrap()).unwrap();
        let pane = Id::parse(value["pane_id"].as_str().unwrap()).unwrap();
        let lease = server
            .shared
            .clients
            .register(&server.shared.auth, secret.clone())
            .unwrap();
        tokio::time::timeout(Duration::from_secs(4), async {
            loop {
                if server.shared.apps.state.lock().unwrap().contexts.len() == 1 {
                    break;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        Self {
            server,
            path,
            secret,
            lease,
            workspace,
            pane,
        }
    }
    fn grant(&self) -> ConnectionGrant {
        self.server
            .shared
            .clients
            .connection(
                &self.server.shared.auth,
                self.secret.clone(),
                self.lease.id(),
            )
            .unwrap()
    }
    fn caller(&self) -> CallerGrant {
        self.server.shared.apps.caller(self.secret.clone()).unwrap()
    }
    fn selection(&self) -> Value {
        let c = self
            .server
            .shared
            .apps
            .catalog(&self.caller(), &self.grant(), self.workspace)
            .unwrap();
        c["candidates"][0]["selection"].clone()
    }
    fn request(&self, change: Value) -> ConfigRequest {
        ConfigRequest::from_value(json!({"operation_id":Id::new().unwrap(),"expected_revision":self.server.shared.panes.source().current_with_revision().unwrap().1,"change":change})).unwrap()
    }
    fn submit(&self, request: ConfigRequest) -> Result<Value> {
        self.server
            .shared
            .apps
            .change(self.caller(), self.grant(), request)
    }
    async fn wait(&self, id: Id) -> Value {
        tokio::time::timeout(Duration::from_secs(4), async {
            loop {
                let v = self.server.shared.apps.journal.test_value(id);
                if matches!(
                    v["status"].as_str(),
                    Some("succeeded" | "rejected" | "uncertain")
                ) {
                    break v;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap()
    }
    async fn change(&self, change: Value) -> Value {
        let request = self.request(change);
        let id = request.operation_id();
        self.submit(request).unwrap();
        self.wait(id).await
    }
    async fn disable(&self) {
        let path = self.path.join("extensions.json");
        let mut config: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        config["extensions"][0]["enabled"] = json!(false);
        std::fs::write(path, serde_json::to_vec(&config).unwrap()).unwrap();
        tokio::time::timeout(Duration::from_secs(4), async {
            loop {
                match self
                    .server
                    .shared
                    .extensions
                    .call(
                        self.secret.clone(),
                        crate::runtime::extensions::Operation::Reload,
                    )
                    .await
                {
                    Ok(_) => break,
                    Err(Error::Busy) => tokio::task::yield_now().await,
                    Err(e) => panic!("disable reload: {e}"),
                }
            }
        })
        .await
        .unwrap();
        tokio::time::timeout(Duration::from_secs(4), async {
            while !self
                .server
                .shared
                .apps
                .state
                .lock()
                .unwrap()
                .contexts
                .is_empty()
            {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
    }
    async fn finish(self) {
        drop(self.lease);
        assert!(self.server.shutdown().await.unwrap().complete);
        std::fs::remove_dir_all(self.path).unwrap();
    }
}
fn outcome(v: &Value) -> Value {
    serde_json::from_str::<Value>(v["result_json"].as_str().unwrap()).unwrap()["outcome"].clone()
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_hub_creates_worker_and_switches_without_spawning_a_second_process() {
    let f = Fixture::new(false).await;
    let selection = f.selection();
    let create = f
        .change(
            json!({"kind":"create","label":"App","workspace_id":f.workspace,"selection":selection}),
        )
        .await;
    let made = outcome(&create);
    let pane = Id::parse(made["pane_id"].as_str().unwrap()).unwrap();
    let tab = made["tab_id"].clone();
    let no_pty = f
        .server
        .shared
        .panes
        .call(f.secret.clone(), Operation::Status(pane.as_uuid()))
        .await;
    let created_doc = f.server.shared.panes.current().unwrap();
    let created_tab = created_doc.snapshot().workspaces[0]
        .tabs
        .iter()
        .find(|t| t.id.to_string() == tab.as_str().unwrap())
        .unwrap();
    assert_eq!(created_tab.label, "App");
    let worker = created_tab.focused_pane_id;
    assert_ne!(worker, pane.as_uuid());
    assert_eq!(
        created_tab
            .panes
            .iter()
            .filter(|p| p.content.terminal().is_some())
            .count(),
        1
    );
    let before = f
        .server
        .shared
        .panes
        .call(f.secret.clone(), Operation::Status(worker))
        .await
        .unwrap();
    let switched = f
        .change(json!({"kind":"set_perspective","tab_id":tab,"perspective":"terminal"}))
        .await;
    let after = f
        .server
        .shared
        .panes
        .call(f.secret.clone(), Operation::Status(worker))
        .await
        .unwrap();
    assert_eq!(before["status"], "running");
    assert_eq!(before["run_id"], after["run_id"]);
    assert_eq!(before["pid"], after["pid"]);
    let view=f.change(json!({"kind":"add_view","tab_id":tab,"pane_id":pane,"view_id":"details","target":"tab","placement":"right","selection":selection})).await;
    let instance = outcome(&view)["instance_id"].clone();
    let moved=f.change(json!({"kind":"move_view","instance_id":instance,"placement":"float","selection":selection})).await;
    let doc = f.server.shared.panes.current().unwrap();
    let actual = doc.snapshot().workspaces[0]
        .tabs
        .iter()
        .flat_map(|t| &t.views)
        .find(|v| v.id.to_string() == instance.as_str().unwrap())
        .unwrap();
    let placement = actual.placement;
    let removed = f
        .change(json!({"kind":"remove_view","instance_id":instance}))
        .await;
    let project=f.change(json!({"kind":"set_project","workspace_id":f.workspace,"project_dir":f.path.to_str().unwrap()})).await;
    let closed = f.change(json!({"kind":"close_pane","pane_id":pane})).await;
    let current = f.server.shared.panes.current().unwrap();
    let disk =
        SessionDocument::parse(&std::fs::read(f.path.join("session.json")).unwrap()).unwrap();
    f.finish().await;
    for v in [create, switched, view, moved, removed, project, closed] {
        assert_eq!(v["status"], "succeeded");
        assert_eq!(v["effect"], "applied");
    }
    assert_eq!(no_pty, Err(Error::NotFound));
    assert_eq!(placement, sodashitsu_domain::ViewPlacement::Float);
    assert_eq!(current.snapshot().workspaces[0].tabs.len(), 2);
    let remaining = current.snapshot().workspaces[0]
        .tabs
        .iter()
        .find(|t| t.id.to_string() == tab.as_str().unwrap())
        .unwrap();
    assert!(remaining.app_perspective.is_none());
    assert_eq!(*current, disk);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn stale_revision_digest_and_unsupported_declaration_reject_before_actual_save() {
    let f = Fixture::new(false).await;
    let before = f.server.shared.panes.current().unwrap();
    let mut selection = f.selection();
    selection["digest"] = json!("0".repeat(64));
    let digest = f
        .change(
            json!({"kind":"create","label":"App","workspace_id":f.workspace,"selection":selection}),
        )
        .await;
    let mut stale = serde_json::to_value(
        f.request(json!({"kind":"set_project","workspace_id":f.workspace,"project_dir":null})),
    )
    .unwrap();
    stale["expected_revision"] = json!(1);
    let stale = ConfigRequest::from_value(stale).unwrap();
    let id = stale.operation_id();
    f.submit(stale).unwrap();
    let revision = f.wait(id).await;
    let tab = before.snapshot().workspaces[0].tabs[0].id;
    let placement=f.change(json!({"kind":"add_view","tab_id":tab,"pane_id":f.pane,"view_id":"details","target":"pane","placement":"band-top","selection":f.selection()})).await;
    let same = Arc::ptr_eq(&before, &f.server.shared.panes.current().unwrap());
    f.finish().await;
    for v in [digest, revision, placement] {
        assert_eq!(v["status"], "rejected");
        assert_eq!(v["effect"], "none");
        assert_eq!(v["error"], "conflict");
    }
    assert!(same);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn explicit_project_requirement_is_checked_at_config_selection_and_not_inferred_from_cwd() {
    let f = Fixture::new(true).await;
    let denied = f
        .change(json!({"kind":"create","label":"App","workspace_id":f.workspace,"selection":f.selection()}))
        .await;
    let project=f.change(json!({"kind":"set_project","workspace_id":f.workspace,"project_dir":f.path.to_str().unwrap()})).await;
    let allowed = f
        .change(json!({"kind":"create","label":"App","workspace_id":f.workspace,"selection":f.selection()}))
        .await;
    f.finish().await;
    assert_eq!(denied["status"], "rejected");
    assert_eq!(denied["effect"], "none");
    assert_eq!(project["status"], "succeeded");
    assert_eq!(allowed["status"], "succeeded");
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn expired_actual_connection_is_rechecked_in_the_hub_after_queue_acceptance() {
    let f = Fixture::new(false).await;
    let before = f.server.shared.panes.current().unwrap();
    let (entered, ready) = tokio::sync::oneshot::channel();
    let (release, blocked) = tokio::sync::oneshot::channel();
    *f.server.shared.apps.control_pause.lock().unwrap() = Some((entered, blocked));
    let lease = f
        .server
        .shared
        .clients
        .register(&f.server.shared.auth, f.secret.clone())
        .unwrap();
    let grant = f
        .server
        .shared
        .clients
        .connection(&f.server.shared.auth, f.secret.clone(), lease.id())
        .unwrap();
    let request = f.request(
        json!({"kind":"create","label":"App","workspace_id":f.workspace,"selection":f.selection()}),
    );
    let id = request.operation_id();
    f.server
        .shared
        .apps
        .change(f.caller(), grant, request)
        .unwrap();
    ready.await.unwrap();
    drop(lease);
    release.send(()).unwrap();
    let result = f.wait(id).await;
    let unchanged = Arc::ptr_eq(&before, &f.server.shared.panes.current().unwrap());
    f.finish().await;
    assert_eq!(result["status"], "rejected");
    assert_eq!(result["error"], "unauthorized");
    assert_eq!(result["effect"], "none");
    assert!(unchanged);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn same_known_intent_is_never_replayed_after_the_source_revision_advances() {
    let f = Fixture::new(false).await;
    let request = f.request(
        json!({"kind":"create","label":"App","workspace_id":f.workspace,"selection":f.selection()}),
    );
    let id = request.operation_id();
    f.submit(request.clone()).unwrap();
    let first = f.wait(id).await;
    let before = f.server.shared.panes.current().unwrap();
    let known = f.submit(request).unwrap();
    let after = f.server.shared.panes.current().unwrap();
    f.finish().await;
    assert_eq!(first, known);
    assert!(Arc::ptr_eq(&before, &after));
    assert_eq!(after.snapshot().workspaces[0].tabs.len(), 2);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn shutdown_waits_for_caller_independent_actual_app_save_before_joining_journal_and_releasing_lease()
 {
    let f = Fixture::new(false).await;
    let (entered, release) = f.server.shared.files.pause_next_domain_save();
    let request = f.request(
        json!({"kind":"create","label":"App","workspace_id":f.workspace,"selection":f.selection()}),
    );
    let id = request.operation_id();
    let broker = f.server.shared.apps.clone();
    let source = f.server.shared.panes.source();
    let path = f.path.clone();
    f.submit(request).unwrap();
    entered.await.unwrap();
    let running = broker.journal.test_value(id);
    drop(f.lease);
    let mut shutdown = tokio::spawn(f.server.shutdown());
    let waited = tokio::time::timeout(Duration::from_millis(30), &mut shutdown)
        .await
        .is_err();
    let locked = matches!(
        Server::start(Config {
            state_dir: path.clone(),
            listen: "127.0.0.1:0".parse().unwrap(),
            tls: None
        })
        .await,
        Err(Error::StateInUse)
    );
    drop(release);
    let report = tokio::time::timeout(Duration::from_secs(5), shutdown)
        .await
        .unwrap()
        .unwrap();
    let result = broker.journal.test_value(id);
    let current = source.current().unwrap();
    std::fs::remove_dir_all(path).unwrap();
    assert!(waited && locked);
    assert_eq!(running["status"], "running");
    assert_eq!(running["effect"], "unknown");
    assert!(report.unwrap().complete);
    assert_eq!(result["status"], "succeeded");
    assert_eq!(result["effect"], "applied");
    assert_eq!(current.snapshot().workspaces[0].tabs.len(), 2);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_replaced_save_with_cleanup_failure_is_published_and_journal_never_reports_none() {
    let f = Fixture::new(false).await;
    let (entered, release) = f.server.shared.files.pause_next_domain_prepared();
    let request = f.request(
        json!({"kind":"create","label":"App","workspace_id":f.workspace,"selection":f.selection()}),
    );
    let id = request.operation_id();
    f.submit(request).unwrap();
    entered.await.unwrap();
    let temporary = std::fs::read_dir(&f.path)
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| {
            p.file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .starts_with(".soda-tmp-")
        })
        .unwrap();
    std::fs::write(temporary.join("foreign"), b"private fixture marker").unwrap();
    release.send(()).unwrap();
    let result = f.wait(id).await;
    let current = f.server.shared.panes.current().unwrap();
    let disk =
        SessionDocument::parse(&std::fs::read(f.path.join("session.json")).unwrap()).unwrap();
    drop(f.lease);
    let stopped = f.server.shutdown().await;
    std::fs::remove_dir_all(f.path).unwrap();
    assert_eq!(result["status"], "uncertain");
    assert_eq!(result["effect"], "applied");
    assert_eq!(result["cleanup_incomplete"], true);
    assert_eq!(
        serde_json::from_str::<Value>(result["result_json"].as_str().unwrap()).unwrap()["published"],
        true
    );
    assert_eq!(*current, disk);
    assert_eq!(current.snapshot().workspaces[0].tabs.len(), 2);
    assert!(stopped.is_err());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn offline_bindings_can_switch_perspective_and_close_app_tab_without_live_author() {
    let f = Fixture::new(false).await;
    let selection = f.selection();
    let create = f
        .change(
            json!({"kind":"create","label":"App","workspace_id":f.workspace,"selection":selection}),
        )
        .await;
    let made = outcome(&create);
    let view=f.change(json!({"kind":"add_view","tab_id":made["tab_id"],"pane_id":made["pane_id"],"view_id":"details","target":"tab","placement":"right","selection":selection})).await;
    f.disable().await;
    let switched = f
        .change(json!({"kind":"set_perspective","tab_id":made["tab_id"],"perspective":"terminal"}))
        .await;
    let removed = f
        .change(json!({"kind":"remove_view","instance_id":outcome(&view)["instance_id"]}))
        .await;
    let project=f.change(json!({"kind":"set_project","workspace_id":f.workspace,"project_dir":f.path.to_str().unwrap()})).await;
    let closed = f
        .change(json!({"kind":"close_tab","tab_id":made["tab_id"]}))
        .await;
    let count = f
        .server
        .shared
        .panes
        .current()
        .unwrap()
        .snapshot()
        .workspaces[0]
        .tabs
        .len();
    f.finish().await;
    for v in [switched, removed, project, closed] {
        assert_eq!(v["status"], "succeeded");
        assert_eq!(v["effect"], "applied");
    }
    assert_eq!(count, 1);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn admitted_save_finishes_after_its_author_stops_and_retains_an_inactive_binding() {
    let f = Fixture::new(false).await;
    let (entered, release) = f.server.shared.files.pause_next_domain_save();
    let request = f.request(
        json!({"kind":"create","label":"App","workspace_id":f.workspace,"selection":f.selection()}),
    );
    let id = request.operation_id();
    f.submit(request).unwrap();
    entered.await.unwrap();
    f.disable().await;
    drop(release);
    let result = f.wait(id).await;
    let catalog = f
        .server
        .shared
        .apps
        .catalog(&f.caller(), &f.grant(), f.workspace)
        .unwrap();
    f.finish().await;
    assert_eq!(result["status"], "succeeded");
    assert_eq!(result["effect"], "applied");
    assert_eq!(catalog["candidates"], json!([]));
    assert_eq!(catalog["instances"].as_array().unwrap().len(), 1);
    assert_eq!(catalog["instances"][0]["active"], false);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn known_result_remains_read_only_when_the_actual_hub_queue_has_no_free_slot() {
    let f = Fixture::new(false).await;
    let request = f.request(
        json!({"kind":"create","label":"App","workspace_id":f.workspace,"selection":f.selection()}),
    );
    let id = request.operation_id();
    f.submit(request.clone()).unwrap();
    let first = f.wait(id).await;
    let mut permits = Vec::new();
    for _ in 0..32 {
        permits.push(f.server.shared.apps.hub.get().unwrap().reserve().unwrap());
    }
    let known = f.submit(request);
    let new = f.submit(
        f.request(json!({"kind":"set_project","workspace_id":f.workspace,"project_dir":null})),
    );
    drop(permits);
    f.finish().await;
    assert_eq!(known.unwrap(), first);
    assert!(matches!(new, Err(Error::Busy)));
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_session_only_topology_http_cannot_bypass_app_or_view_admission() {
    let f = Fixture::new(false).await;
    let selection = f.selection();
    let create = f
        .change(
            json!({"kind":"create","label":"App","workspace_id":f.workspace,"selection":selection}),
        )
        .await;
    let made = outcome(&create);
    let before = f.server.shared.panes.current().unwrap();
    let terminal_tab = before.snapshot().workspaces[0].tabs[0].id;
    let app_worker = before.snapshot().workspaces[0]
        .tabs
        .iter()
        .find(|t| t.id.to_string() == made["tab_id"].as_str().unwrap())
        .unwrap()
        .focused_pane_id;
    let view=f.change(json!({"kind":"add_view","tab_id":terminal_tab,"pane_id":f.pane,"view_id":"details","target":"tab","placement":"right","selection":selection})).await;
    assert_eq!(view["status"], "succeeded");
    let before = f.server.shared.panes.current().unwrap();
    let cookie = format!("soda_rust_session={}", f.secret.expose());
    let _ = rustls::crypto::ring::default_provider().install_default();
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(4))
        .build()
        .unwrap();
    let mut statuses = Vec::new();
    for body in [
        json!({"op":"close_pane","pane_id":made["pane_id"]}),
        json!({"op":"close_pane","pane_id":app_worker}),
        json!({"op":"close_tab","tab_id":made["tab_id"],"expected_pane_ids":null}),
        json!({"op":"close_pane","pane_id":f.pane}),
    ] {
        statuses.push(
            client
                .post(format!("{}/api/v1/workspace-operations", f.server.url()))
                .header("cookie", &cookie)
                .json(&body)
                .send()
                .await
                .unwrap()
                .status(),
        );
    }
    let removed = client
        .delete(format!(
            "{}/api/v1/workspaces/{}",
            f.server.url(),
            f.workspace
        ))
        .header("cookie", &cookie)
        .send()
        .await
        .unwrap()
        .status();
    let unchanged = Arc::ptr_eq(&before, &f.server.shared.panes.current().unwrap());
    // The same view-anchor deletion is allowed through actual grant/revision admission.
    let closed = f
        .change(json!({"kind":"close_pane","pane_id":f.pane}))
        .await;
    f.finish().await;
    assert!(
        statuses.iter().all(|s| *s == reqwest::StatusCode::CONFLICT),
        "{statuses:?}"
    );
    assert_eq!(removed, reqwest::StatusCode::CONFLICT);
    assert!(unchanged);
    assert_eq!(closed["status"], "succeeded");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn failed_create_save_never_publishes_half_the_app_and_worker() {
    let f = Fixture::new(false).await;
    let before = f.server.shared.panes.current().unwrap();
    let (entered, release) = f.server.shared.files.pause_next_domain_save();
    let request = f.request(
        json!({"kind":"create","label":"App","workspace_id":f.workspace,"selection":f.selection()}),
    );
    let id = request.operation_id();
    f.submit(request).unwrap();
    entered.await.unwrap();
    let mut disk = serde_json::to_value(&*before).unwrap();
    disk["snapshot"]["saved_ms"] = json!(u64::MAX);
    std::fs::write(
        f.path.join("session.json"),
        serde_json::to_vec(&disk).unwrap(),
    )
    .unwrap();
    drop(release);
    let receipt = f.wait(id).await;
    let after = f.server.shared.panes.current().unwrap();
    assert!(Arc::ptr_eq(&before, &after));
    assert_ne!(receipt["status"], "succeeded");
    drop(f.lease);
    let _ = f.server.shutdown().await;
    std::fs::remove_dir_all(f.path).unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn create_rejects_missing_project_without_falling_back_to_home_or_current() {
    let f = Fixture::new(false).await;
    let missing = f.path.join("missing-project");
    let project = f.change(json!({"kind":"set_project","workspace_id":f.workspace,"project_dir":missing.to_str().unwrap()})).await;
    assert_eq!(project["status"], "succeeded");
    let before = f.server.shared.panes.current().unwrap();
    let create = f.change(json!({"kind":"create","label":"App","workspace_id":f.workspace,"selection":f.selection()})).await;
    let after = f.server.shared.panes.current().unwrap();
    assert_eq!(create["status"], "rejected");
    assert_eq!(create["effect"], "none");
    assert!(Arc::ptr_eq(&before, &after));
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn last_worker_close_through_apps_removes_tab_and_stops_worker() {
    let f = Fixture::new(false).await;
    let selection = f.selection();
    let created = f
        .change(
            json!({"kind":"create","label":"App","workspace_id":f.workspace,"selection":selection}),
        )
        .await;
    let made = outcome(&created);
    let before = f.server.shared.panes.current().unwrap();
    let tab = before.snapshot().workspaces[0]
        .tabs
        .iter()
        .find(|t| t.id.to_string() == made["tab_id"].as_str().unwrap())
        .unwrap();
    let worker = tab.focused_pane_id;
    let app = Id::parse(made["pane_id"].as_str().unwrap())
        .unwrap()
        .as_uuid();
    assert_eq!(
        f.server
            .shared
            .panes
            .call(f.secret.clone(), Operation::Status(worker))
            .await
            .unwrap()["status"],
        "running"
    );
    let closed = f
        .change(json!({"kind":"close_pane","pane_id":worker}))
        .await;
    assert_eq!(closed["status"], "succeeded");
    let after = f.server.shared.panes.current().unwrap();
    assert!(
        !after.snapshot().workspaces[0]
            .tabs
            .iter()
            .any(|t| t.id.to_string() == made["tab_id"].as_str().unwrap())
    );
    assert_eq!(
        f.server
            .shared
            .panes
            .call(f.secret.clone(), Operation::Status(worker))
            .await,
        Err(Error::NotFound)
    );
    assert_eq!(
        f.server
            .shared
            .panes
            .call(f.secret.clone(), Operation::Status(app))
            .await,
        Err(Error::NotFound)
    );
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn builtin_app_and_views_use_real_journal_without_extension_context() {
    let f = Fixture::new(false).await;
    f.disable().await;
    let no_project = f
        .change(json!({"kind":"create_builtin","workspace_id":f.workspace,"label":"開発"}))
        .await;
    assert_eq!(no_project["status"], "rejected");
    let project = f.change(json!({"kind":"set_project","workspace_id":f.workspace,"project_dir":f.path.to_str().unwrap()})).await;
    assert_eq!(project["status"], "succeeded");
    let created = f
        .change(json!({"kind":"create_builtin","workspace_id":f.workspace,"label":"開発"}))
        .await;
    assert_eq!(created["status"], "succeeded");
    let made = outcome(&created);
    let tab = made["tab_id"].clone();
    let pane = made["pane_id"].clone();
    let document = f.server.shared.panes.current().unwrap();
    let actual = document.snapshot().workspaces[0]
        .tabs
        .iter()
        .find(|t| t.id.to_string() == tab.as_str().unwrap())
        .unwrap();
    assert_eq!(actual.label, "開発");
    assert_eq!(
        actual
            .panes
            .iter()
            .filter(|p| p.content.terminal().is_some())
            .count(),
        1
    );
    assert!(actual.panes.iter().any(|p| matches!(&p.content, PaneContent::App { binding } if binding.extension_key == BUILTIN_WORKSPACE)));
    let invalid = f.change(json!({"kind":"add_builtin_view","tab_id":tab,"pane_id":pane,"view_id":"files","placement":"top"})).await;
    assert_eq!(invalid["status"], "rejected");
    let added = f.change(json!({"kind":"add_builtin_view","tab_id":tab,"pane_id":pane,"view_id":"files","placement":"left"})).await;
    assert_eq!(added["status"], "succeeded");
    let instance = outcome(&added)["instance_id"].clone();
    let invalid_move = f
        .change(json!({"kind":"move_builtin_view","instance_id":instance,"placement":"bottom"}))
        .await;
    assert_eq!(invalid_move["status"], "rejected");
    let moved = f
        .change(json!({"kind":"move_builtin_view","instance_id":instance,"placement":"right"}))
        .await;
    assert_eq!(moved["status"], "succeeded");
    let current = f.server.shared.panes.current().unwrap();
    let view = current.snapshot().workspaces[0]
        .tabs
        .iter()
        .flat_map(|t| &t.views)
        .find(|v| v.id.to_string() == instance.as_str().unwrap())
        .unwrap();
    assert_eq!(view.extension_key, BUILTIN_WORKSPACE);
    assert_eq!(view.target, sodashitsu_domain::ViewTarget::Tab);
    assert_eq!(view.placement, sodashitsu_domain::ViewPlacement::Right);
    let switched = f
        .change(json!({"kind":"set_perspective","tab_id":tab,"perspective":"terminal"}))
        .await;
    let removed = f
        .change(json!({"kind":"remove_view","instance_id":instance}))
        .await;
    let cleared = f
        .change(json!({"kind":"set_project","workspace_id":f.workspace,"project_dir":null}))
        .await;
    let closed = f.change(json!({"kind":"close_tab","tab_id":tab})).await;
    for result in [switched, removed, cleared, closed] {
        assert_eq!(result["status"], "succeeded");
    }
    f.finish().await;
}

#[test]
fn builtin_definition_rejects_unknown_and_cross_definition_placements() {
    use sodashitsu_domain::ViewPlacement::*;
    assert!(builtin_view("files", Left));
    assert!(!builtin_view("files", Bottom));
    assert!(builtin_view("file", Bottom));
    assert!(builtin_view("git-graph", Bottom));
    assert!(!builtin_view("git-graph", Left));
    assert!(builtin_view("git-diff", Right));
    assert!(!builtin_view("development", Right));
}
