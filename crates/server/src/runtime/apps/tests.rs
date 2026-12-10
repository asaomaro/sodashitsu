use super::*;
use crate::{
    auth::{Command, Reply},
    runtime::{
        auth_command,
        lifecycle::{ClientLease, ConnectionGrant},
        storage::StateFiles,
    },
};
use serde_json::{Value, json};
use sodashitsu_domain::{AppEdit, SessionDocument, Snapshot, ViewPlacement, ViewTarget, Workspace};
use sodashitsu_extension_host::controller::{
    Controller, Options,
    ports::{BusinessError, Features, HandlerFuture, NoServices, Ports},
};
use std::{
    os::unix::fs::{DirBuilderExt, PermissionsExt},
    path::PathBuf,
    time::Duration,
};
struct TestPorts {
    apps: Arc<Broker>,
    base: NoServices,
}
impl Ports for TestPorts {
    fn features(&self, c: &RunContext) -> std::result::Result<Features, BusinessError> {
        self.apps
            .admitted(c)
            .map_err(|_| BusinessError::internal())?;
        self.base.features(c)
    }
    fn handle<'a>(
        &'a self,
        c: &'a RunContext,
        r: &'a sodashitsu_extension_host::request::Request,
    ) -> HandlerFuture<'a> {
        self.base.handle(c, r)
    }
    fn stopped(&self, c: &RunContext) {
        self.apps.stopped(c);
    }
}
pub(super) struct Fixture {
    path: PathBuf,
    files: Arc<StateFiles>,
    source: Source,
    pub(super) apps: Arc<Broker>,
    controller: Controller,
    pub(super) auth: AuthService,
    clients: Arc<Clients>,
    pub(super) secret: Secret,
    pub(super) token: Secret,
    lease: ClientLease,
    workspace: Id,
    pane: uuid::Uuid,
}
impl Fixture {
    pub(super) async fn new(requires_project: bool) -> Self {
        let path = std::env::temp_dir().join(format!(
            "soda-app-catalog-{}",
            sodashitsu_domain::new_id().unwrap()
        ));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&path)
            .unwrap();
        let clients = Clients::new();
        let (files, existing) = StateFiles::open(path.clone(), clients.clone())
            .await
            .unwrap();
        let empty = files.initialize_domain(existing).await.unwrap();
        let w = Workspace::single(path.to_str().unwrap().into(), "/bin/sh".into()).unwrap();
        let workspace = Id::from_uuid(w.id).unwrap();
        let pane = w.tabs[0].panes[0].id;
        let mut s = Snapshot::empty(0);
        s.workspaces.push(w);
        let document = Arc::new(SessionDocument::new(s).unwrap());
        let save = files.save_domain(empty, document.clone()).await.unwrap();
        assert_eq!(save.result, Ok(()));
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
            panic!("token")
        };
        let Reply::Login {
            session_id: Some(secret),
        } = auth_command(
            &auth,
            Command::Login {
                token: token.clone(),
            },
        )
        .await
        .unwrap()
        else {
            panic!("login")
        };
        let lease = clients.register(&auth, secret.clone()).unwrap();
        let source = Source::new(document);
        let apps = Broker::new(source.clone(), clients.clone(), auth.clone()).unwrap();
        registration(&path, "Current app", requires_project);
        let mut options = Options::new(path.clone(), path.clone(), path.clone());
        options
            .base_env
            .insert("HOME".into(), path.clone().into_os_string());
        let controller = Controller::with_ports(
            options,
            Arc::new(TestPorts {
                apps: apps.clone(),
                base: NoServices::new().unwrap(),
            }),
        )
        .unwrap();
        source.bind_scope(controller.link()).unwrap();
        controller.start().await.unwrap();
        tokio::time::timeout(Duration::from_secs(4), async {
            loop {
                if apps.state.lock().unwrap().contexts.len() == 1 {
                    break;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        Self {
            path,
            files,
            source,
            apps,
            controller,
            auth,
            clients,
            secret,
            token,
            lease,
            workspace,
            pane,
        }
    }
    fn grant(&self) -> ConnectionGrant {
        self.lease.grant(&self.auth).unwrap()
    }
    fn catalog(&self) -> Result<Value> {
        self.apps.catalog(
            &self.apps.caller(self.secret.clone())?,
            &self.grant(),
            self.workspace,
        )
    }
    fn context(&self) -> Arc<RunContext> {
        self.apps
            .state
            .lock()
            .unwrap()
            .contexts
            .values()
            .next()
            .unwrap()
            .clone()
    }
    async fn publish(&self, doc: SessionDocument) {
        let expected = self.source.current().unwrap();
        let document = Arc::new(doc);
        let saved = self
            .files
            .save_domain(expected.clone(), document.clone())
            .await
            .unwrap();
        assert_eq!(saved.result, Ok(()));
        self.source
            .publish_fixture(&expected, document, &self.clients)
            .unwrap();
    }
    async fn add_binding(&self) -> uuid::Uuid {
        let doc = self.source.current().unwrap();
        let c = self.context();
        let change = doc
            .plan_app(
                AppEdit::Create {
                    workspace_id: self.workspace.as_uuid(),
                    extension_key: c.app_declarations().key().into(),
                    label: "App".into(),
                    cwd: "/tmp".into(),
                    shell: "/bin/sh".into(),
                },
                1,
            )
            .unwrap();
        let pane = change.added[0].id;
        self.publish(change.document).await;
        pane
    }
    /// Journal-only clock tests must not advance the real child's reap timers.
    /// Keep authentication/source alive, but join OS work before pausing Tokio time.
    pub(super) async fn finish_extensions_before_virtual_time(&self) {
        assert!(self.controller.stop().await.complete);
    }
    pub(super) async fn finish(self) {
        let report = self.controller.stop().await;
        self.apps.shutdown().await.unwrap();
        self.clients.stop();
        drop(self.lease);
        auth_command(&self.auth, Command::Shutdown).await.unwrap();
        self.auth.wait_stopped().await.unwrap();
        while self.files.in_flight() != 0 {
            tokio::task::yield_now().await;
        }
        drop(self.controller);
        drop(self.apps);
        drop(self.source);
        drop(self.auth);
        drop(self.files);
        std::fs::remove_dir_all(self.path).unwrap();
        assert!(report.complete);
    }
}
pub(super) fn registration(path: &std::path::Path, title: &str, requires_project: bool) {
    let value = json!({"schema_version":1,"extensions":[{"id":"fixture","execution":{"kind":"native","program":"/bin/sleep","args":["60"]},"main_view":{"title":title,"display":"main","requires_project":requires_project},"views":[{"id":"details","title":"Details","placements":["right","float"],"targets":["tab","pane"]}]}]});
    std::fs::write(
        path.join("extensions.json"),
        serde_json::to_vec(&value).unwrap(),
    )
    .unwrap();
    std::fs::set_permissions(
        path.join("extensions.json"),
        std::fs::Permissions::from_mode(0o600),
    )
    .unwrap();
}
async fn reload(controller: &Controller) {
    tokio::time::timeout(Duration::from_secs(4), async {
        loop {
            match controller.reload().await {
                Ok(()) => break,
                Err(sodashitsu_extension_host::controller::Error::Busy) => {
                    tokio::time::sleep(Duration::from_millis(5)).await
                }
                Err(_) => panic!("fixture reload failed"),
            }
        }
    })
    .await
    .unwrap();
}
#[tokio::test]
async fn admitted_catalog_uses_current_private_declarations_and_current_domain_bindings() {
    let f = Fixture::new(false).await;
    let c = f.context();
    let terminal = f.pane;
    let app = f.add_binding().await;
    let doc = f.source.current().unwrap();
    let tab = doc.snapshot().workspaces[0].tabs.last().unwrap().id;
    let change = doc
        .plan_app(
            AppEdit::AddView {
                tab_id: tab,
                pane_id: app,
                target: ViewTarget::Tab,
                placement: ViewPlacement::Right,
                extension_key: c.app_declarations().key().into(),
                view_id: "details".into(),
            },
            2,
        )
        .unwrap();
    let instance = change.document.snapshot().workspaces[0]
        .tabs
        .last()
        .unwrap()
        .views[0]
        .id;
    f.publish(change.document).await;
    let result = f.catalog();
    let current = f.source.current_with_revision().unwrap();
    f.finish().await;
    let value = result.unwrap();
    assert_eq!(value["source_revision"], current.1);
    assert_eq!(value["candidates"].as_array().unwrap().len(), 1);
    assert_eq!(
        value["candidates"][0]["selection"]["extension_key"],
        c.app_declarations().key()
    );
    assert_eq!(
        value["candidates"][0]["selection"]["run_id"],
        c.authority.run_id().as_str()
    );
    assert_eq!(
        value["candidates"][0]["selection"]["digest"],
        c.app_declarations().digest().to_hex()
    );
    assert_eq!(
        value["candidates"][0]["main"]["declaration"]["title"],
        "Current app"
    );
    assert_eq!(value["instances"].as_array().unwrap().len(), 2);
    assert!(
        value["instances"]
            .as_array()
            .unwrap()
            .iter()
            .all(|v| v["pane_id"] != terminal.to_string())
    );
    assert_eq!(value["instances"][0]["active"], true);
    assert_eq!(value["instances"][1]["instance_id"], instance.to_string());
    assert_eq!(
        value["instances"][1]["display_name"],
        instance.simple().to_string()
    );
}
#[tokio::test]
async fn missing_explicit_project_and_unsupported_placement_stay_inactive_without_fallback() {
    let f = Fixture::new(true).await;
    let c = f.context();
    let app = f.add_binding().await;
    let first = f.catalog();
    let mut s = f.source.current().unwrap().snapshot().clone();
    s.workspaces[0].project_dir = Some(f.path.to_str().unwrap().into());
    f.publish(SessionDocument::new(s).unwrap()).await;
    let project = f.catalog();
    let doc = f.source.current().unwrap();
    let tab = doc.snapshot().workspaces[0].tabs.last().unwrap().id;
    let change = doc
        .plan_app(
            AppEdit::AddView {
                tab_id: tab,
                pane_id: app,
                target: ViewTarget::Pane,
                placement: ViewPlacement::BandTop,
                extension_key: c.app_declarations().key().into(),
                view_id: "details".into(),
            },
            3,
        )
        .unwrap();
    f.publish(change.document).await;
    let bad = f.catalog();
    f.finish().await;
    let first = first.unwrap();
    assert_eq!(first["candidates"][0]["main"]["reason"], "project_required");
    assert_eq!(first["instances"][0]["active"], false);
    assert_eq!(project.unwrap()["instances"][0]["active"], true);
    let value = bad.unwrap();
    assert_eq!(value["instances"][1]["reason"], "placement_not_supported");
    assert_eq!(value["instances"][1]["active"], false);
}
#[tokio::test]
async fn declaration_restart_keeps_instance_id_but_uses_only_the_new_admitted_run() {
    let f = Fixture::new(false).await;
    f.add_binding().await;
    let old = f.catalog().unwrap();
    let context = f.context();
    registration(&f.path, "New current app", false);
    reload(&f.controller).await;
    tokio::time::timeout(Duration::from_secs(4), async {
        loop {
            let changed = f
                .apps
                .state
                .lock()
                .unwrap()
                .contexts
                .values()
                .any(|c| c.authority.run_id() != context.authority.run_id());
            if changed {
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let new = f.catalog();
    let old_is_stale = !context.authority.is_current();
    f.finish().await;
    let new = new.unwrap();
    assert!(old_is_stale);
    assert_eq!(
        old["instances"][0]["instance_id"],
        new["instances"][0]["instance_id"]
    );
    assert_ne!(old["instances"][0]["run_id"], new["instances"][0]["run_id"]);
    assert_eq!(
        new["candidates"][0]["main"]["declaration"]["title"],
        "New current app"
    );
}
#[tokio::test]
async fn caller_capability_is_a_real_session_and_catalog_requires_its_live_connection() {
    let f = Fixture::new(false).await;
    let caller = f.apps.caller(f.secret.clone()).unwrap();
    let grant = f.grant();
    let allowed = caller.check();
    f.clients.stop();
    let denied = f.apps.catalog(&caller, &grant, f.workspace);
    let caller_denied = caller.check();
    f.finish().await;
    assert!(allowed.is_ok());
    assert_eq!(denied, Err(Error::Unauthorized));
    assert_eq!(caller_denied, Err(Error::Unauthorized));
}
#[test]
fn catalog_encoded_budget_counts_escaped_json_without_allocating_an_encoded_copy() {
    let within = json!({"v":"x".repeat(sodashitsu_apps::limits::CATALOG_BYTES-8)});
    assert_eq!(
        super::catalog::catalog_bytes(&within),
        Ok(sodashitsu_apps::limits::CATALOG_BYTES)
    );
    let escaped = json!({"v":"\\".repeat(sodashitsu_apps::limits::CATALOG_BYTES/2)});
    assert_eq!(super::catalog::catalog_bytes(&escaped), Err(Error::Busy));
}

#[tokio::test]
async fn caller_session_is_independent_of_screens_but_foreign_session_grants_are_rejected() {
    let f = Fixture::new(false).await;
    let caller = f.apps.caller(f.secret.clone()).unwrap();
    let Reply::Login {
        session_id: Some(second),
    } = auth_command(
        &f.auth,
        Command::Login {
            token: f.token.clone(),
        },
    )
    .await
    .unwrap()
    else {
        panic!("second login")
    };
    let lease = f.clients.register(&f.auth, second.clone()).unwrap();
    let foreign = lease.grant(&f.auth).unwrap();
    let crossed = f.apps.catalog(&caller, &foreign, f.workspace);
    drop(lease);
    let no_screen = f.apps.caller(second).and_then(|g| g.check());
    auth_command(
        &f.auth,
        Command::Logout {
            session_id: f.secret.clone(),
        },
    )
    .await
    .unwrap();
    let revoked = caller.check();
    f.finish().await;
    assert_eq!(crossed, Err(Error::Unauthorized));
    assert!(no_screen.is_ok());
    assert_eq!(revoked, Err(Error::Unauthorized));
}

#[tokio::test]
async fn catalog_http_uses_actual_same_session_connection_and_rejects_fake_or_expired_ids() {
    use crate::runtime::{Config, Server, panes::Operation};
    let path = std::env::temp_dir().join(format!(
        "soda-app-catalog-http-{}",
        sodashitsu_domain::new_id().unwrap()
    ));
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&path)
        .unwrap();
    registration(&path, "HTTP app", false);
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
    } = auth_command(
        &server.shared.auth,
        Command::Login {
            token: token.clone(),
        },
    )
    .await
    .unwrap()
    else {
        panic!("login")
    };
    let made = server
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
    let workspace = made["workspace_id"].as_str().unwrap();
    let url = format!("{}/api/v1/apps/catalog", server.url());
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
    let lease = server
        .shared
        .clients
        .register(&server.shared.auth, secret.clone())
        .unwrap();
    let connection = lease.id().to_string();
    let cookie = format!("soda_rust_session={}", secret.expose());
    let _ = rustls::crypto::ring::default_provider().install_default();
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(4))
        .build()
        .unwrap();
    let unauthorized = client
        .post(&url)
        .json(&json!({"workspace_id":workspace}))
        .send()
        .await
        .unwrap()
        .status();
    let missing = client
        .post(&url)
        .json(&json!({"workspace_id":workspace}))
        .header("cookie", &cookie)
        .send()
        .await
        .unwrap()
        .status();
    let fake = client
        .post(&url)
        .json(&json!({"workspace_id":workspace}))
        .header("cookie", &cookie)
        .header("soda-connection-id", "screen")
        .send()
        .await
        .unwrap()
        .status();
    let response = client
        .post(&url)
        .json(&json!({"workspace_id":workspace}))
        .header("cookie", &cookie)
        .header("soda-connection-id", &connection)
        .send()
        .await
        .unwrap();
    let success = response.status();
    let value = response.json::<Value>().await.unwrap();
    let Reply::Login {
        session_id: Some(second),
    } = auth_command(&server.shared.auth, Command::Login { token })
        .await
        .unwrap()
    else {
        panic!("second login")
    };
    let crossed = client
        .post(&url)
        .json(&json!({"workspace_id":workspace}))
        .header("cookie", format!("soda_rust_session={}", second.expose()))
        .header("soda-connection-id", &connection)
        .send()
        .await
        .unwrap()
        .status();
    let query = client
        .post(format!("{url}?unknown=1"))
        .json(&json!({"workspace_id":workspace}))
        .header("cookie", &cookie)
        .header("soda-connection-id", &connection)
        .send()
        .await
        .unwrap()
        .status();
    drop(lease);
    let expired = client
        .post(&url)
        .json(&json!({"workspace_id":workspace}))
        .header("cookie", &cookie)
        .header("soda-connection-id", &connection)
        .send()
        .await
        .unwrap()
        .status();
    let report = server.shutdown().await.unwrap();
    std::fs::remove_dir_all(path).unwrap();
    assert_eq!(unauthorized, reqwest::StatusCode::UNAUTHORIZED);
    assert_eq!(missing, reqwest::StatusCode::BAD_REQUEST);
    assert_eq!(fake, reqwest::StatusCode::BAD_REQUEST);
    assert_eq!(success, reqwest::StatusCode::OK);
    assert_eq!(value["workspace_id"], workspace);
    assert_eq!(
        value["candidates"][0]["main"]["declaration"]["title"],
        "HTTP app"
    );
    assert_eq!(crossed, reqwest::StatusCode::UNAUTHORIZED);
    assert_eq!(query, reqwest::StatusCode::FORBIDDEN);
    assert_eq!(expired, reqwest::StatusCode::UNAUTHORIZED);
    assert!(report.complete);
}

#[tokio::test]
async fn removed_declaration_and_disabled_run_leave_the_saved_binding_inactive() {
    let f = Fixture::new(false).await;
    f.add_binding().await;
    let before = f.catalog().unwrap();
    let key = before["instances"][0]["extension_key"].clone();
    let mut config: Value =
        serde_json::from_slice(&std::fs::read(f.path.join("extensions.json")).unwrap()).unwrap();
    config["extensions"][0]
        .as_object_mut()
        .unwrap()
        .remove("main_view");
    std::fs::write(
        f.path.join("extensions.json"),
        serde_json::to_vec(&config).unwrap(),
    )
    .unwrap();
    reload(&f.controller).await;
    tokio::time::timeout(Duration::from_secs(4), async {
        loop {
            let ready = f
                .apps
                .state
                .lock()
                .unwrap()
                .contexts
                .values()
                .any(|c| c.app_declarations().main_view().is_none());
            if ready {
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let missing = f.catalog();
    config["extensions"][0]["enabled"] = json!(false);
    std::fs::write(
        f.path.join("extensions.json"),
        serde_json::to_vec(&config).unwrap(),
    )
    .unwrap();
    reload(&f.controller).await;
    let disabled = f.catalog();
    let actual = f.source.current().unwrap();
    f.finish().await;
    let missing = missing.unwrap();
    assert_eq!(missing["instances"][0]["reason"], "declaration_missing");
    let disabled = disabled.unwrap();
    assert_eq!(disabled["candidates"], json!([]));
    assert_eq!(disabled["instances"][0]["active"], false);
    assert_eq!(
        before["instances"][0]["instance_id"],
        disabled["instances"][0]["instance_id"]
    );
    assert_eq!(disabled["instances"][0]["extension_key"], key);
    assert_eq!(actual.snapshot().workspaces[0].tabs.len(), 2);
}

#[tokio::test]
async fn catalog_rejects_document_changed_between_candidate_probe_and_final_guard() {
    let f = Fixture::new(false).await;
    let (entered, ready) = std::sync::mpsc::channel();
    let (release, blocked) = std::sync::mpsc::channel();
    *f.apps.catalog_pause.lock().unwrap() = Some(CatalogPause {
        entered,
        release: blocked,
    });
    let broker = f.apps.clone();
    let caller = f.apps.caller(f.secret.clone()).unwrap();
    let grant = f.grant();
    let workspace = f.workspace;
    let read = std::thread::spawn(move || broker.catalog(&caller, &grant, workspace));
    // The test controls a real in-progress read after its immutable snapshot,
    // while holding no Registry, document, model or auth guard.
    ready.recv_timeout(Duration::from_secs(3)).unwrap();
    let mut next = f.source.current().unwrap().snapshot().clone();
    next.saved_ms += 1;
    f.publish(SessionDocument::new(next).unwrap()).await;
    release.send(()).unwrap();
    let result = read.join().unwrap();
    f.finish().await;
    assert_eq!(result, Err(Error::Conflict));
}

#[tokio::test]
async fn catalog_rejects_admitted_context_set_changed_after_its_candidate_probe() {
    let f = Fixture::new(false).await;
    let (entered, ready) = std::sync::mpsc::channel();
    let (release, blocked) = std::sync::mpsc::channel();
    *f.apps.catalog_pause.lock().unwrap() = Some(CatalogPause {
        entered,
        release: blocked,
    });
    let broker = f.apps.clone();
    let caller = f.apps.caller(f.secret.clone()).unwrap();
    let grant = f.grant();
    let workspace = f.workspace;
    let read = std::thread::spawn(move || broker.catalog(&caller, &grant, workspace));
    ready.recv_timeout(Duration::from_secs(3)).unwrap();
    let mut config: Value =
        serde_json::from_slice(&std::fs::read(f.path.join("extensions.json")).unwrap()).unwrap();
    let mut second = config["extensions"][0].clone();
    second["id"] = json!("second");
    config["extensions"].as_array_mut().unwrap().push(second);
    std::fs::write(
        f.path.join("extensions.json"),
        serde_json::to_vec(&config).unwrap(),
    )
    .unwrap();
    reload(&f.controller).await;
    tokio::time::timeout(Duration::from_secs(4), async {
        loop {
            if f.apps.state.lock().unwrap().contexts.len() == 2 {
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    release.send(()).unwrap();
    let result = read.join().unwrap();
    f.finish().await;
    assert_eq!(result, Err(Error::Conflict));
}
