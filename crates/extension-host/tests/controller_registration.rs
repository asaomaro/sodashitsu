#![cfg(all(feature = "controller", target_os = "linux", target_env = "gnu"))]
mod store_common;
use serde_json::json;
use sodashitsu_extension_host::{
    controller::{
        Controller, Error, Options,
        actions::{WriteProgress, WriteTicket},
        model::{Decision, RunId, SessionSnapshot, Workspace},
        ports::{BusinessError, Features, HandlerFuture, NoServices, Ports, RunContext},
        registration::{RegistrationRead, RegistrationTarget},
    },
    registration::{Document, Entry, RegistrationEdit, Scope},
    store::{StoreError, edit::SourceVersion},
};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};
use store_common::{Temp, directory, mode};
struct Screens {
    base: NoServices,
    live: Mutex<BTreeSet<String>>,
}
impl Ports for Screens {
    fn features(&self, c: &RunContext) -> Result<Features, BusinessError> {
        self.base.features(c)
    }
    fn handle<'a>(
        &'a self,
        c: &'a RunContext,
        r: &'a sodashitsu_extension_host::request::Request,
    ) -> HandlerFuture<'a> {
        self.base.handle(c, r)
    }
    fn is_screen(&self, id: &str) -> bool {
        self.live.lock().unwrap().contains(id)
    }
}
struct Harness {
    temp: Temp,
    controller: Controller,
    screens: Arc<Screens>,
    client: String,
}
impl Harness {
    fn new() -> Self {
        let temp = Temp::new();
        let state = temp.0.join("state");
        let session = temp.0.join("session");
        directory(&state);
        directory(&session);
        let client = RunId::new().unwrap().as_str().to_owned();
        // A trusted core-adapter fixture, not a product HTTP/session grant.
        // Real WS/session authorization is verified by the server integration slice.
        let screens = Arc::new(Screens {
            base: NoServices::new().unwrap(),
            live: Mutex::new(BTreeSet::from([client.clone()])),
        });
        let controller = Controller::with_ports(
            Options::new(state, session, temp.0.clone()),
            screens.clone(),
        )
        .unwrap();
        Self {
            temp,
            controller,
            screens,
            client,
        }
    }
    fn user(&self) -> PathBuf {
        self.temp.0.join("state/extensions.json")
    }
    fn project(&self, name: &str, id: &str) -> PathBuf {
        let root = self.temp.0.join(name);
        directory(root.join(".soda"));
        put(
            &root.join(".soda/extensions.json"),
            vec![native(id, Scope::Project)],
        );
        root
    }
    fn publish(&self, roots: &[(String, PathBuf)]) {
        self.controller
            .publish_snapshot(SessionSnapshot {
                workspaces: roots
                    .iter()
                    .map(|(id, root)| Workspace {
                        id: id.clone(),
                        cwd: root.to_str().unwrap().into(),
                        project_dir: Some(root.to_str().unwrap().into()),
                    })
                    .collect(),
                panes: vec![],
            })
            .unwrap();
    }
}
fn native(id: &str, scope: Scope) -> Entry {
    Entry::from_value(
        json!({"id":id,"execution":{"kind":"native","program":"/bin/sleep","args":["60"]}}),
        scope,
    )
    .unwrap()
}
fn put(path: &Path, entries: Vec<Entry>) {
    fs::write(
        path,
        json!({"schema_version":1,"extensions":entries}).to_string(),
    )
    .unwrap();
    mode(path, 0o600);
}
async fn read(c: &Controller, target: RegistrationTarget) -> RegistrationRead {
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            match c.read_registration(target.clone()).await {
                Ok(value) => return value,
                Err(Error::Busy) => tokio::time::sleep(Duration::from_millis(5)).await,
                Err(error) => panic!("read {error:?}"),
            }
        }
    })
    .await
    .unwrap()
}
fn version(read: &RegistrationRead) -> SourceVersion {
    read.result().as_ref().unwrap().version().clone()
}
async fn start_edit(
    h: &Harness,
    target: RegistrationTarget,
    version: SourceVersion,
    edit: RegistrationEdit,
) -> WriteTicket {
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            match h.controller.edit_registration(
                &h.client,
                target.clone(),
                version.clone(),
                edit.clone(),
            ) {
                Ok(ticket) => return ticket,
                // These synchronous admission errors own no write. This fixture retry
                // does not model automatic replay after a lost HTTP response.
                Err(Error::Busy)
                | Err(Error::Check(
                    sodashitsu_extension_host::controller::reconcile::CheckError::WritePending,
                )) => tokio::time::sleep(Duration::from_millis(5)).await,
                Err(error) => panic!("start {error:?}"),
            }
        }
    })
    .await
    .unwrap()
}
async fn finish(ticket: &WriteTicket) -> WriteProgress {
    let value = tokio::time::timeout(Duration::from_secs(5), ticket.wait())
        .await
        .unwrap();
    assert!(ticket.completed_at().is_some());
    value
}
async fn saved(
    h: &Harness,
    target: RegistrationTarget,
    version: SourceVersion,
    edit: RegistrationEdit,
) -> WriteTicket {
    let ticket = start_edit(h, target, version, edit).await;
    assert!(matches!(
        finish(&ticket).await,
        WriteProgress::Finished(Ok(_))
    ));
    ticket
}
async fn eventually<T>(mut observation: impl FnMut() -> Option<T>) -> T {
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if let Some(value) = observation() {
                return value;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap()
}
fn run(c: &Controller, key: &str) -> Option<RunId> {
    c.snapshot()
        .into_iter()
        .find(|v| v.key == key)
        .and_then(|v| v.run_id)
}
fn changed(entry: &Entry) -> Entry {
    let mut value = entry.to_value();
    value["description"] = json!("changed");
    Entry::from_value(value, entry.scope()).unwrap()
}
#[tokio::test]
async fn user_edits_reconcile_only_the_affected_run_and_identical_replace_is_a_noop() {
    let h = Harness::new();
    put(
        &h.user(),
        vec![native("keep", Scope::User), native("edit", Scope::User)],
    );
    h.controller.start().await.unwrap();
    let keep = eventually(|| run(&h.controller, "user:keep")).await;
    let old = eventually(|| run(&h.controller, "user:edit")).await;
    let initial = read(&h.controller, RegistrationTarget::User).await;
    let current = initial.result().as_ref().unwrap().document().entries()[1].clone();
    let ticket = saved(
        &h,
        RegistrationTarget::User,
        version(&initial),
        RegistrationEdit::replace("edit", current.clone()),
    )
    .await;
    assert!(matches!(
        ticket.progress(),
        WriteProgress::Finished(Ok(sodashitsu_extension_host::store::WriteReport {
            changed: false
        }))
    ));
    assert_eq!(run(&h.controller, "user:edit"), Some(old.clone()));
    assert_eq!(run(&h.controller, "user:keep"), Some(keep.clone()));
    let next = read(&h.controller, RegistrationTarget::User).await;
    saved(
        &h,
        RegistrationTarget::User,
        version(&next),
        RegistrationEdit::add(native("added", Scope::User)),
    )
    .await;
    eventually(|| run(&h.controller, "user:added")).await;
    assert_eq!(run(&h.controller, "user:edit"), Some(old.clone()));
    assert_eq!(run(&h.controller, "user:keep"), Some(keep.clone()));
    let next = read(&h.controller, RegistrationTarget::User).await;
    saved(
        &h,
        RegistrationTarget::User,
        version(&next),
        RegistrationEdit::replace("edit", changed(&current)),
    )
    .await;
    let replaced = eventually(|| run(&h.controller, "user:edit").filter(|id| id != &old)).await;
    assert_eq!(run(&h.controller, "user:keep"), Some(keep.clone()));
    let next = read(&h.controller, RegistrationTarget::User).await;
    saved(
        &h,
        RegistrationTarget::User,
        version(&next),
        RegistrationEdit::remove("edit"),
    )
    .await;
    eventually(|| (!h.controller.snapshot().iter().any(|v| v.key == "user:edit")).then_some(()))
        .await;
    assert_ne!(Some(replaced), run(&h.controller, "user:edit"));
    assert_eq!(run(&h.controller, "user:keep"), Some(keep));
    assert!(h.controller.stop().await.complete);
}
#[tokio::test]
async fn rejected_file_version_can_stop_only_the_target_and_reconciles_actual_saved_truth() {
    let h = Harness::new();
    put(
        &h.user(),
        vec![native("keep", Scope::User), native("edit", Scope::User)],
    );
    h.controller.start().await.unwrap();
    let keep = eventually(|| run(&h.controller, "user:keep")).await;
    let old = eventually(|| run(&h.controller, "user:edit")).await;
    let before = read(&h.controller, RegistrationTarget::User).await;
    let replacement = changed(&before.result().as_ref().unwrap().document().entries()[1]);
    let mut bytes = fs::read(h.user()).unwrap();
    bytes.push(b'\n');
    fs::write(h.user(), &bytes).unwrap();
    let ticket = start_edit(
        &h,
        RegistrationTarget::User,
        version(&before),
        RegistrationEdit::replace("edit", replacement),
    )
    .await;
    assert!(matches!(
        finish(&ticket).await,
        WriteProgress::Finished(Err(StoreError::ConfigurationChanged))
    ));
    assert_eq!(fs::read(h.user()).unwrap(), bytes);
    eventually(|| run(&h.controller, "user:edit").filter(|id| id != &old)).await;
    assert_eq!(run(&h.controller, "user:keep"), Some(keep));
    assert!(
        Document::parse(&bytes, Scope::User).unwrap().entries()[1]
            .description()
            .is_none()
    );
    assert!(h.controller.stop().await.complete);
}
#[tokio::test]
async fn changed_project_requires_a_new_approval_and_does_not_touch_another_root() {
    let h = Harness::new();
    let a = h.project("a", "project");
    let b = h.project("b", "project");
    let a_id = RunId::new().unwrap().as_str().to_owned();
    let b_id = RunId::new().unwrap().as_str().to_owned();
    h.publish(&[(a_id.clone(), a.clone()), (b_id, b.clone())]);
    h.controller.start().await.unwrap();
    let desired = h.controller.registrations();
    assert_eq!(desired.len(), 2);
    assert!(desired.iter().all(|d| d.decision == Decision::Pending));
    for d in &desired {
        let ticket = tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                match h.controller.decide(&h.client, &d.key, d.digest, true) {
                    Ok(t) => break t,
                    Err(Error::Busy) => tokio::time::sleep(Duration::from_millis(5)).await,
                    Err(e) => panic!("approve {e:?}"),
                }
            }
        })
        .await
        .unwrap();
        assert!(matches!(
            finish(&ticket).await,
            WriteProgress::Finished(Ok(_))
        ));
    }
    let key_a = desired
        .iter()
        .find(|d| d.root.as_deref() == a.to_str())
        .unwrap()
        .key
        .clone();
    let key_b = desired
        .iter()
        .find(|d| d.root.as_deref() == b.to_str())
        .unwrap()
        .key
        .clone();
    eventually(|| run(&h.controller, &key_a)).await;
    let b_run = eventually(|| run(&h.controller, &key_b)).await;
    let approvals = fs::read(h.temp.0.join("session/extension-approvals.json")).unwrap();
    let b_raw = fs::read(b.join(".soda/extensions.json")).unwrap();
    let target = RegistrationTarget::project(a_id).unwrap();
    let before = read(&h.controller, target.clone()).await;
    let replacement = changed(&before.result().as_ref().unwrap().document().entries()[0]);
    saved(
        &h,
        target.clone(),
        version(&before),
        RegistrationEdit::replace("project", replacement),
    )
    .await;
    eventually(|| {
        h.controller
            .snapshot()
            .iter()
            .any(|v| v.key == key_a && v.decision == Decision::Pending && v.run_id.is_none())
            .then_some(())
    })
    .await;
    assert_eq!(run(&h.controller, &key_b), Some(b_run.clone()));
    let current = read(&h.controller, target.clone()).await;
    saved(
        &h,
        target,
        version(&current),
        RegistrationEdit::remove("project"),
    )
    .await;
    eventually(|| (!h.controller.snapshot().iter().any(|v| v.key == key_a)).then_some(())).await;
    assert_eq!(run(&h.controller, &key_b), Some(b_run));
    assert_eq!(fs::read(b.join(".soda/extensions.json")).unwrap(), b_raw);
    assert_eq!(
        fs::read(h.temp.0.join("session/extension-approvals.json")).unwrap(),
        approvals
    );
    assert!(h.controller.stop().await.complete);
}
#[tokio::test]
async fn accepted_project_io_keeps_its_captured_root_after_workspace_retargeting() {
    use sodashitsu_persist::{
        file::ParentDir,
        lock::{LockLease, LockOptions},
        operation::{OperationPool, Outcome},
    };
    let h = Harness::new();
    let a = h.project("a", "project");
    let b = h.project("b", "other");
    let id = RunId::new().unwrap().as_str().to_owned();
    h.publish(&[(id.clone(), a.clone())]);
    h.controller.start().await.unwrap();
    let target = RegistrationTarget::project(id.clone()).unwrap();
    let before = read(&h.controller, target.clone()).await;
    let b_raw = fs::read(b.join(".soda/extensions.json")).unwrap();
    let lock_dir = a.join(".soda");
    let (ready, entered) = tokio::sync::oneshot::channel();
    let (resume, gate) = std::sync::mpsc::channel();
    let lock = OperationPool::new()
        .start(Duration::from_secs(10), move |ctx| {
            let parent = ParentDir::open(ctx, &lock_dir)?;
            let lease = LockLease::acquire(
                ctx,
                &parent,
                Path::new("extensions.json"),
                LockOptions::default(),
            )?;
            ready.send(()).unwrap();
            gate.recv().unwrap();
            lease.release()
        })
        .unwrap();
    entered.await.unwrap();
    let ticket = start_edit(
        &h,
        target,
        version(&before),
        RegistrationEdit::remove("project"),
    )
    .await;
    h.publish(&[(id, b.clone())]);
    resume.send(()).unwrap();
    assert!(matches!(lock.wait().await, Outcome::Finished(Ok(()))));
    assert!(matches!(
        finish(&ticket).await,
        WriteProgress::Finished(Ok(_))
    ));
    assert!(
        Document::parse(
            &fs::read(a.join(".soda/extensions.json")).unwrap(),
            Scope::Project
        )
        .unwrap()
        .entries()
        .is_empty()
    );
    assert_eq!(fs::read(b.join(".soda/extensions.json")).unwrap(), b_raw);
    assert!(h.controller.stop().await.complete);
}
#[tokio::test]
async fn unregistered_and_closed_core_adapter_clients_cannot_begin_an_edit() {
    let h = Harness::new();
    h.controller.start().await.unwrap();
    let current = read(&h.controller, RegistrationTarget::User).await;
    for client in [RunId::new().unwrap().as_str().to_owned(), "screen".into()] {
        assert!(matches!(
            h.controller.edit_registration(
                &client,
                RegistrationTarget::User,
                version(&current),
                RegistrationEdit::add(native("denied", Scope::User))
            ),
            Err(Error::ScreenRequired)
        ));
    }
    h.screens.live.lock().unwrap().clear();
    assert!(matches!(
        h.controller.edit_registration(
            &h.client,
            RegistrationTarget::User,
            version(&current),
            RegistrationEdit::add(native("denied", Scope::User))
        ),
        Err(Error::ScreenRequired)
    ));
    assert!(!h.user().exists());
    assert!(h.controller.pending_write().is_none());
    assert!(h.controller.stop().await.complete);
}
