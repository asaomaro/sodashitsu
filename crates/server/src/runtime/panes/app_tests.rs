use super::*;
use crate::{
    auth::{Command, Reply, Secret},
    runtime::{Config, Server, ServerHandle, auth_command},
};
use sodashitsu_domain::{
    AppBinding, AppEdit, Edit, PaneContent, Snapshot, ViewPlacement, ViewTarget,
};
use std::path::PathBuf;
struct Temp(PathBuf);
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn app_document() -> SessionDocument {
    let mut w = Workspace::single("/tmp".into(), "/bin/cat".into()).unwrap();
    w.tabs[0].panes[0].content = PaneContent::App {
        binding: AppBinding {
            id: sodashitsu_domain::new_id().unwrap(),
            extension_key: "opaque:fixture".into(),
        },
    };
    let mut s = Snapshot::empty(0);
    s.workspaces.push(w);
    SessionDocument::new(s).unwrap()
}
async fn start(document: SessionDocument) -> (Temp, ServerHandle, Secret) {
    let path = std::env::temp_dir().join(format!(
        "soda-app-hub-{}",
        sodashitsu_domain::new_id().unwrap()
    ));
    let (files, existing) = StateFiles::open(path.clone(), Clients::new())
        .await
        .unwrap();
    let initial = files.initialize_domain(existing).await.unwrap();
    let report = files
        .save_domain(initial, Arc::new(document))
        .await
        .unwrap();
    assert_eq!(report.result, Ok(()));
    while files.in_flight() != 0 {
        tokio::task::yield_now().await;
    }
    drop(files);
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
    (Temp(path), server, secret)
}
// Public app mutations require the actual current session/connection/revision,
// including restored inactive bindings with no running author.
async fn app_change(server: &ServerHandle, secret: Secret, change: Value) -> Result<Value> {
    let lease = server
        .shared
        .clients
        .register(&server.shared.auth, secret.clone())?;
    let grant =
        server
            .shared
            .clients
            .connection(&server.shared.auth, secret.clone(), lease.id())?;
    let caller = server.shared.apps.caller(secret)?;
    let id = sodashitsu_apps::Id::new().unwrap();
    let request=sodashitsu_apps::ConfigRequest::from_value(json!({"operation_id":id,"expected_revision":server.shared.panes.source().current_with_revision()?.1,"change":change})).unwrap();
    server
        .shared
        .apps
        .change(caller.clone(), grant.clone(), request)?;
    let result = tokio::time::timeout(std::time::Duration::from_secs(4), async {
        loop {
            let value = server.shared.apps.config_operation(&caller, &grant, id)?;
            match value["status"].as_str() {
                Some("succeeded") => break Ok(value),
                Some("rejected" | "uncertain") => break Err(Error::Conflict),
                _ => tokio::task::yield_now().await,
            }
        }
    })
    .await
    .unwrap();
    drop(lease);
    result
}
#[tokio::test]
async fn restored_app_has_no_terminal_slot_and_closes_and_restarts_with_current_ids() {
    let doc = app_document();
    let app = doc.snapshot().workspaces[0].tabs[0].panes[0].id;
    let (temp, server, secret) = start(doc.clone()).await;
    let no_info = server
        .shared
        .panes
        .call(secret.clone(), Operation::Info(app))
        .await;
    let no_start = server
        .shared
        .panes
        .call(secret.clone(), Operation::Start(app))
        .await;
    let restored = server.shared.panes.current().unwrap();
    let closed = app_change(&server, secret, json!({"kind":"close_pane","pane_id":app})).await;
    let after = server.shared.panes.current().unwrap();
    let stopped = server.shutdown().await.unwrap();
    let restart = Server::start(Config {
        state_dir: temp.0.clone(),
        listen: "127.0.0.1:0".parse().unwrap(),
        tls: None,
    })
    .await
    .unwrap();
    let reboot = restart.shared.panes.current().unwrap();
    let stopped_again = restart.shutdown().await.unwrap();
    assert_eq!(*restored, doc);
    assert_eq!(no_info, Err(Error::NotFound));
    assert_eq!(no_start, Err(Error::NotFound));
    assert!(closed.is_ok());
    assert!(after.snapshot().workspaces.is_empty());
    assert_eq!(after, reboot);
    assert!(stopped.complete && stopped_again.complete);
}
#[tokio::test]
async fn total_pane_budget_counts_apps_even_with_zero_terminal_slots() {
    let mut s = Snapshot::empty(0);
    for _ in 0..sodashitsu_domain::MAX_PANES {
        s.workspaces
            .push(app_document().into_snapshot().workspaces.remove(0));
    }
    let doc = SessionDocument::new(s).unwrap();
    let (temp, server, secret) = start(doc.clone()).await;
    let denied = server
        .shared
        .panes
        .call(
            secret.clone(),
            Operation::Create {
                cwd: "/tmp".into(),
                shell: "/does-not-exist-soda-fixture".into(),
            },
        )
        .await;
    let first = doc.snapshot().workspaces[0].tabs[0].id;
    let removed = app_change(&server, secret, json!({"kind":"close_tab","tab_id":first})).await;
    let after = server.shared.panes.current().unwrap();
    let stopped = server.shutdown().await.unwrap();
    assert_eq!(denied, Err(Error::Busy));
    assert!(removed.is_ok());
    assert_eq!(
        after.snapshot().workspaces.len(),
        sodashitsu_domain::MAX_PANES - 1
    );
    assert!(stopped.complete);
    drop(temp);
}
#[tokio::test]
async fn closing_app_reanchors_tab_view_without_retiring_live_terminal() {
    let doc = app_document();
    let w = &doc.snapshot().workspaces[0];
    let (tid, app) = (w.tabs[0].id, w.tabs[0].panes[0].id);
    let split = doc
        .plan(
            Edit::SplitPane {
                pane_id: app,
                direction: sodashitsu_domain::Direction::Right,
                ratio: 0.5,
                cwd: "/tmp".into(),
                shell: "/bin/cat".into(),
            },
            1,
        )
        .unwrap();
    let terminal = split.added[0].id;
    let mut doc = split.document;
    for target in [ViewTarget::Tab, ViewTarget::Pane] {
        doc = doc
            .plan_app(
                AppEdit::AddView {
                    tab_id: tid,
                    pane_id: app,
                    target,
                    extension_key: "opaque:fixture".into(),
                    view_id: "side".into(),
                    placement: ViewPlacement::Right,
                },
                2,
            )
            .unwrap()
            .document;
    }
    let instance = doc.snapshot().workspaces[0].tabs[0].views[0].id;
    let (temp, server, secret) = start(doc).await;
    let started = server
        .shared
        .panes
        .call(secret.clone(), Operation::Start(terminal))
        .await
        .unwrap();
    let before = server
        .shared
        .panes
        .call(secret.clone(), Operation::Status(terminal))
        .await
        .unwrap();
    let closed = app_change(
        &server,
        secret.clone(),
        json!({"kind":"close_pane","pane_id":app}),
    )
    .await;
    let after = server
        .shared
        .panes
        .call(secret.clone(), Operation::Status(terminal))
        .await;
    let current = server.shared.panes.current().unwrap();
    let removed = app_change(&server, secret, json!({"kind":"close_tab","tab_id":tid})).await;
    let stopped = server.shutdown().await.unwrap();
    assert!(started["started"].as_bool().unwrap());
    assert_eq!(before["status"], "running");
    assert!(closed.is_ok());
    let after = after.unwrap();
    assert_eq!(after["status"], "running");
    assert_eq!(before["run_id"], after["run_id"]);
    assert_eq!(before["pid"], after["pid"]);
    let tab = &current.snapshot().workspaces[0].tabs[0];
    assert_eq!(tab.views.len(), 1);
    assert_eq!(tab.views[0].id, instance);
    assert_eq!(tab.views[0].pane_id, terminal);
    assert!(removed.is_ok() && stopped.complete);
    drop(temp);
}

#[tokio::test]
async fn trusted_app_plan_launches_worker_but_never_allocates_an_app_slot() {
    use sodashitsu_extension_host::controller::{Controller, Options};
    let path = std::env::temp_dir().join(format!(
        "soda-app-plan-owner-{}",
        sodashitsu_domain::new_id().unwrap()
    ));
    let temp = Temp(path.clone());
    let clients = Clients::new();
    let (files, existing) = StateFiles::open(path.clone(), clients.clone())
        .await
        .unwrap();
    let empty = files.initialize_domain(existing).await.unwrap();
    let mut s = Snapshot::empty(0);
    s.workspaces
        .push(Workspace::single("/tmp".into(), "/bin/cat".into()).unwrap());
    let document = Arc::new(SessionDocument::new(s).unwrap());
    assert_eq!(
        files
            .save_domain(empty, document.clone())
            .await
            .unwrap()
            .result,
        Ok(())
    );
    let source = Source::new(document.clone());
    let controller = Controller::new(Options::new(path.clone(), path.clone(), path)).unwrap();
    source.bind_scope(controller.link()).unwrap();
    let auth = AuthService::start(
        files.clone(),
        crate::auth::Options::default(),
        clients.clone(),
    )
    .unwrap();
    auth_command(&auth, Command::Initialize).await.unwrap();
    let mut state =
        State::new(source.clone(), files.clone(), auth.clone(), clients.clone()).unwrap();
    let old_ids: Vec<_> = state.slots.keys().copied().collect();
    let change = document
        .plan_app(
            AppEdit::Create {
                workspace_id: document.snapshot().workspaces[0].id,
                extension_key: "opaque:trusted-plan".into(),
                label: "App".into(),
                cwd: "/tmp".into(),
                shell: "/bin/sh".into(),
            },
            1,
        )
        .unwrap();
    let app = change.added[0].id;
    let worker = change.added[1].id;
    // Internal plan-consumer contract, not the future public app admission/API.
    let result = state.apply_change(document, change).await;
    let now = source.current().unwrap();
    let worker_started = state
        .slots
        .get(&worker)
        .is_some_and(|s| s.handle.is_some() && s.run_id.is_some());
    let no_app_slot = !state.slots.contains_key(&app);
    if let Some(slot) = state.slots.get_mut(&worker) {
        slot.retire().await.unwrap();
    }
    state.guard.complete = true;
    drop(state);
    controller.stop().await;
    auth_command(&auth, Command::Shutdown).await.unwrap();
    auth.wait_stopped().await.unwrap();
    while files.in_flight() != 0 {
        tokio::task::yield_now().await;
    }
    assert!(result.is_ok() && no_app_slot && worker_started);
    assert!(!old_ids.contains(&worker));
    assert_eq!(now.snapshot().workspaces[0].tabs.len(), 2);
    drop(auth);
    drop(files);
    drop(controller);
    drop(temp);
}
