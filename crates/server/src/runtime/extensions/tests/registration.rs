//! Actual auth/connection registry and actor ownership; HTTP/WS is the next slice.
use super::super::{Host, Operation, Options, control, registration as api};
use super::{BlockedResolver, directory};
use crate::{
    auth::{self, AuthService, Secret},
    runtime::{
        Error, auth_command, finish_auth,
        lifecycle::{ClientLease, Clients},
        storage::StateFiles,
    },
};
use serde_json::{Value, json};
use sodashitsu_domain::{SessionDocument, Snapshot, Workspace};
use sodashitsu_extension_host::{
    controller::{Controller, runtime::LaunchResolver},
    registration::{Entry, RegistrationEdit, Scope},
    store::edit::SourceVersion,
};
use std::{
    os::unix::fs::PermissionsExt,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::sync::{oneshot, watch};
use uuid::Uuid;
struct Harness {
    path: PathBuf,
    host: Arc<Host>,
    files: Arc<StateFiles>,
    clients: Arc<Clients>,
    auth: AuthService,
    a: Secret,
    b: Secret,
    leases: Vec<ClientLease>,
    documents: watch::Sender<Arc<SessionDocument>>,
}
impl Harness {
    async fn new(resolver: Option<Arc<dyn LaunchResolver>>) -> Self {
        let path = directory();
        if resolver.is_some() {
            std::fs::write(path.join("extensions.json"),json!({"schema_version":1,"extensions":[{"id":"blocked","execution":{"kind":"native","program":"/bin/sleep","args":["60"]}}]}).to_string()).unwrap();
            std::fs::set_permissions(
                path.join("extensions.json"),
                std::fs::Permissions::from_mode(0o600),
            )
            .unwrap();
        }
        let clients = Clients::new();
        let (files, _) = StateFiles::open(path.clone(), clients.clone())
            .await
            .unwrap();
        let auth =
            AuthService::start(files.clone(), auth::Options::default(), clients.clone()).unwrap();
        auth_command(&auth, auth::Command::Initialize)
            .await
            .unwrap();
        let token = match auth_command(&auth, auth::Command::EnsureToken)
            .await
            .unwrap()
        {
            auth::Reply::TokenIssue {
                token: Some(token), ..
            } => token,
            other => panic!("{other:?}"),
        };
        async fn login(auth: &AuthService, token: Secret) -> Secret {
            match auth_command(auth, auth::Command::Login { token })
                .await
                .unwrap()
            {
                auth::Reply::Login {
                    session_id: Some(id),
                } => id,
                other => panic!("{other:?}"),
            }
        }
        let a = login(&auth, token.clone()).await;
        let b = login(&auth, token).await;
        let leases = vec![
            clients.register(&auth, a.clone()).unwrap(),
            clients.register(&auth, b.clone()).unwrap(),
        ];
        let mut options = Options::new(path.clone(), path.clone(), path.clone());
        if let Some(resolver) = resolver {
            options.resolver = resolver;
        }
        let controller = Controller::with_ports(
            options,
            Arc::new(control::ScreenPorts::new(clients.clone()).unwrap()),
        )
        .unwrap();
        let (documents, receiver) = watch::channel(Arc::new(SessionDocument::empty(0)));
        let host = Arc::new(
            Host::own(
                controller,
                files.clone(),
                clients.clone(),
                auth.clone(),
                receiver,
            )
            .unwrap(),
        );
        Self {
            path,
            host,
            files,
            clients,
            auth,
            a,
            b,
            leases,
            documents,
        }
    }
    async fn ready(&self) {
        tokio::time::timeout(Duration::from_secs(3), async {
            while !self.host.view()["ready"].as_bool().unwrap() {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
    }
    async fn read(&self) -> Value {
        tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                match self
                    .host
                    .call(
                        self.a.clone(),
                        Operation::RegistrationRead(api::Target::User {}),
                    )
                    .await
                {
                    Ok(value) => break value,
                    Err(Error::Busy) => tokio::time::sleep(Duration::from_millis(5)).await,
                    Err(error) => panic!("read {error:?}"),
                }
            }
        })
        .await
        .unwrap()
    }
    fn request(
        &self,
        id: Uuid,
        version: &str,
        grant_owner: usize,
        edit: RegistrationEdit,
    ) -> api::EditRequest {
        api::EditRequest {
            operation_id: id,
            target: api::Target::User {},
            version: SourceVersion::from_hex(version).unwrap(),
            edit,
            grant: self.leases[grant_owner].grant(&self.auth).unwrap(),
        }
    }
    async fn result(&self, id: Uuid) -> Value {
        tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                let value = self.host.registration_operation(&self.a, id).unwrap();
                if matches!(
                    value["status"].as_str(),
                    Some("succeeded" | "failed" | "rejected" | "cancelled" | "timed_out")
                ) {
                    break value;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap()
    }
    async fn finish(self) {
        drop(self.leases);
        self.clients.stop();
        self.host.wait_stopped().await.unwrap();
        finish_auth(&self.auth, &self.files).await.unwrap();
        drop(self.host);
        drop(self.auth);
        drop(self.files);
        std::fs::remove_dir_all(self.path).unwrap();
    }
}
fn add(id: &str) -> RegistrationEdit {
    RegistrationEdit::add(
        Entry::from_value(
            json!({"id":id,"enabled":false,"execution":{"kind":"native","program":"/fixture"}}),
            Scope::User,
        )
        .unwrap(),
    )
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn registered_owner_edits_keep_known_results_and_hide_them_from_other_sessions_and_domains() {
    let mut h = Harness::new(None).await;
    h.ready().await;
    let before = h.read().await;
    assert_eq!(before["status"], "ready");
    assert_eq!(before["exists"], false);
    let id = sodashitsu_domain::new_id().unwrap();
    let request = h.request(id, before["version"].as_str().unwrap(), 0, add("added"));
    let response = h
        .host
        .call(h.a.clone(), Operation::RegistrationEdit(request))
        .await
        .unwrap();
    assert_eq!(response["operation_id"], id.to_string());
    assert_eq!(h.host.operation(&h.a, id), Err(Error::NotFound));
    assert_eq!(
        h.host.registration_operation(&h.b, id),
        Err(Error::NotFound)
    );
    let result = h.result(id).await;
    assert_eq!(result["status"], "succeeded");
    assert_eq!(result["effect"], "replaced");
    assert_eq!(
        result["change"],
        json!({"kind":"registration_add","target":{"scope":"user"},"id":"added","may_stop_run":false})
    );
    assert!(result["change"].get("entry").is_none());
    let duplicate = h.request(id, before["version"].as_str().unwrap(), 0, add("other"));
    assert_eq!(
        h.host
            .call(h.a.clone(), Operation::RegistrationEdit(duplicate))
            .await,
        Err(Error::Conflict)
    );
    let after = h.read().await;
    assert_eq!(after["document"]["extensions"][0]["id"], "added");
    assert_eq!(after["document"]["extensions"].as_array().unwrap().len(), 1);
    let foreign = sodashitsu_domain::new_id().unwrap();
    let request = h.request(
        foreign,
        after["version"].as_str().unwrap(),
        1,
        RegistrationEdit::remove("added"),
    );
    assert_eq!(
        h.host
            .call(h.a.clone(), Operation::RegistrationEdit(request))
            .await,
        Err(Error::Unauthorized)
    );
    let rejected = h.result(foreign).await;
    assert_eq!(rejected["status"], "rejected");
    assert_eq!(rejected["effect"], "none");
    assert_eq!(rejected["error"], "unauthorized");
    assert_eq!(h.read().await["version"], after["version"]);
    let invalid = sodashitsu_domain::new_id().unwrap();
    let request = h.request(
        invalid,
        after["version"].as_str().unwrap(),
        0,
        RegistrationEdit::remove("BAD"),
    );
    assert_eq!(
        h.host
            .call(h.a.clone(), Operation::RegistrationEdit(request))
            .await,
        Err(Error::InvalidInput)
    );
    assert_eq!(
        h.host.registration_operation(&h.a, invalid),
        Err(Error::NotFound)
    );
    let closed_id = sodashitsu_domain::new_id().unwrap();
    let request = h.request(
        closed_id,
        after["version"].as_str().unwrap(),
        0,
        RegistrationEdit::remove("added"),
    );
    drop(h.leases.remove(0));
    assert_eq!(
        h.host
            .call(h.a.clone(), Operation::RegistrationEdit(request))
            .await,
        Err(Error::Unauthorized)
    );
    assert_eq!(h.result(closed_id).await["effect"], "none");
    assert_eq!(h.read().await["version"], after["version"]);
    h.finish().await;
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn registration_read_never_publishes_a_new_unnotified_domain_snapshot() {
    let h = Harness::new(None).await;
    h.ready().await;
    let root = h.path.join("project");
    std::fs::create_dir(&root).unwrap();
    std::fs::create_dir(root.join(".git")).unwrap();
    std::fs::write(root.join(".git/HEAD"), b"ref: refs/heads/main\n").unwrap();
    let workspace = Workspace::single(root.to_str().unwrap().into(), "/bin/sh".into()).unwrap();
    let id = workspace.id;
    let mut snapshot = Snapshot::empty(0);
    snapshot.workspaces.push(workspace);
    let document = Arc::new(SessionDocument::new(snapshot).unwrap());
    // Mutate the watched value without notifying: only an erroneous read-side
    // publish could make this workspace known before an explicit Reload.
    h.documents.send_if_modified(|current| {
        *current = document;
        false
    });
    let observed = h
        .host
        .call(
            h.a.clone(),
            Operation::RegistrationRead(api::Target::User {}),
        )
        .await;
    assert!(observed.is_ok() || observed == Err(Error::Busy));
    let target = sodashitsu_extension_host::controller::registration::RegistrationTarget::project(
        id.to_string(),
    )
    .unwrap();
    async fn core_read(
        host: &Host,
        target: sodashitsu_extension_host::controller::registration::RegistrationTarget,
    ) -> Result<
        sodashitsu_extension_host::controller::registration::RegistrationRead,
        sodashitsu_extension_host::controller::Error,
    > {
        tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                match host.controller.read_registration(target.clone()).await {
                    Err(sodashitsu_extension_host::controller::Error::Busy) => {
                        tokio::time::sleep(Duration::from_millis(5)).await
                    }
                    result => break result,
                }
            }
        })
        .await
        .unwrap()
    }
    assert!(
        matches!(
            core_read(&h.host, target.clone()).await,
            Err(sodashitsu_extension_host::controller::Error::NotFound)
        ),
        "registration read published the unnotified workspace"
    );
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            match h.host.call(h.a.clone(), Operation::Reload).await {
                Ok(_) => break,
                Err(Error::Busy) => tokio::time::sleep(Duration::from_millis(5)).await,
                Err(error) => panic!("reload {error:?}"),
            }
        }
    })
    .await
    .unwrap();
    let value = core_read(&h.host, target).await.unwrap();
    assert_eq!(value.root(), root.to_str());
    assert!(!root.join(".soda").exists());
    h.finish().await;
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn full_owner_queue_never_reserves_an_unaccepted_registration_intent() {
    let (entered, entry) = oneshot::channel();
    let (release, blocked) = std::sync::mpsc::channel();
    let h = Harness::new(Some(Arc::new(BlockedResolver {
        entered: Mutex::new(Some(entered)),
        release: Mutex::new(blocked),
    })))
    .await;
    tokio::time::timeout(Duration::from_secs(3), entry)
        .await
        .unwrap()
        .unwrap();
    let mut calls = Vec::new();
    for _ in 0..8 {
        let host = h.host.clone();
        let secret = h.a.clone();
        calls.push(tokio::spawn(async move {
            host.call(secret, Operation::RegistrationRead(api::Target::User {}))
                .await
        }));
    }
    tokio::time::timeout(Duration::from_secs(1), async {
        while h.host.send.capacity() != 0 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let id = sodashitsu_domain::new_id().unwrap();
    let request = h.request(id, &"0".repeat(64), 0, add("unaccepted"));
    assert_eq!(
        h.host
            .call(h.a.clone(), Operation::RegistrationEdit(request))
            .await,
        Err(Error::Busy)
    );
    assert_eq!(
        h.host.registration_operation(&h.a, id),
        Err(Error::NotFound)
    );
    release.send(()).unwrap();
    for call in calls {
        assert_eq!(call.await.unwrap().unwrap()["status"], "ready");
    }
    assert!(
        !std::fs::read_to_string(h.path.join("extensions.json"))
            .unwrap()
            .contains("unaccepted")
    );
    h.finish().await;
}
