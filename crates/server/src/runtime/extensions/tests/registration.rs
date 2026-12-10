//! Actual auth/connection registry and actor ownership; HTTP/WS is the next slice.
use super::super::{Host, Operation, Options, Source, control, registration as api};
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
use sodashitsu_domain::SessionDocument;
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
use tokio::sync::oneshot;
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
        let receiver = Source::new(Arc::new(SessionDocument::empty(0)));
        let displays = crate::runtime::displays::Broker::new(
            receiver.clone(),
            clients.clone(),
            options.clock.clone(),
        )
        .unwrap();
        let controller = Controller::with_ports(
            options,
            Arc::new(control::ScreenPorts::new(clients.clone(), displays.clone(), None).unwrap()),
        )
        .unwrap();
        let host = Arc::new(
            Host::own(
                controller,
                files.clone(),
                clients.clone(),
                auth.clone(),
                receiver.clone(),
                displays,
                crate::runtime::apps::Broker::new(receiver, clients.clone(), auth.clone()).unwrap(),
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
    // 初期maintenanceとの競合は正規のbusy。終端effect noneを確認した場合だけ、
    // 別のknown IDで新しい試験操作を明示的に作る。同じID/不明な結果は再送しない。
    let (id, response, result) = tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            let id = sodashitsu_domain::new_id().unwrap();
            let request = h.request(id, before["version"].as_str().unwrap(), 0, add("added"));
            let response = h
                .host
                .call(h.a.clone(), Operation::RegistrationEdit(request))
                .await
                .unwrap();
            let result = h.result(id).await;
            if result["status"] == "rejected"
                && result["error"] == "busy"
                && result["effect"] == "none"
            {
                tokio::time::sleep(Duration::from_millis(10)).await;
                continue;
            }
            break (id, response, result);
        }
    })
    .await
    .unwrap();
    assert_eq!(response["operation_id"], id.to_string());
    assert_eq!(h.host.operation(&h.a, id), Err(Error::NotFound));
    assert_eq!(
        h.host.registration_operation(&h.b, id),
        Err(Error::NotFound)
    );
    assert_eq!(result["status"], "succeeded", "error={}", result["error"]);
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
        match call.await.unwrap() {
            Ok(value) => assert_eq!(value["status"], "ready"),
            // queuedであっても実controllerのmaintenanceはreadと競合し得る。
            Err(Error::Busy) => {}
            Err(error) => panic!("queued read: {error:?}"),
        }
    }
    assert_eq!(h.read().await["status"], "ready");
    assert!(
        !std::fs::read_to_string(h.path.join("extensions.json"))
            .unwrap()
            .contains("unaccepted")
    );
    h.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn package_install_is_owned_and_can_be_looked_up_after_the_reply() {
    use super::super::package_management::{Request, Roots};
    use sodashitsu_extension_host::trust::Digest;
    use sodashitsu_extension_package::{Builder, Manifest};
    let h = Harness::new(None).await;
    h.ready().await;
    let manifest = Manifest::parse(json!({"schema_version":1,"id":"fixture","version":"1.0.0","name":"Fixture","description":"inert","execution":{"kind":"native","entry":"program","target":{"os":"linux","arch":std::env::consts::ARCH}},"files":[{"path":"program","executable":true}]}).to_string().as_bytes()).unwrap();
    let mut builder = Builder::new(manifest);
    builder.push("program", b"inert").unwrap();
    let file = h.path.join("fixture.sodaplugin");
    std::fs::write(&file, builder.finish().unwrap()).unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
    let view = h
        .host
        .package_cache
        .discover(
            &h.host.controller,
            &h.a,
            &Roots::fixture(h.path.clone()),
            || true,
        )
        .await
        .unwrap();
    let candidate = &view["candidates"][0];
    let key = candidate["key"].as_str().unwrap().to_owned();
    let digest = Digest::from_hex(candidate["digest"].as_str().unwrap()).unwrap();
    let id = sodashitsu_domain::new_id().unwrap();
    let request = Request {
        operation_id: id,
        key: key.clone(),
        digest,
        grant: h.leases[0].grant(&h.auth).unwrap(),
        enable: false,
        binding: None,
    };
    let reply = h
        .host
        .call(h.a.clone(), Operation::Package(request))
        .await
        .unwrap();
    assert_eq!(
        reply["change"],
        json!({"kind":"package_install","target":{"scope":"user"}})
    );
    assert_eq!(h.host.operation(&h.b, id), Err(Error::NotFound));
    let result = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let receipt = h.host.operation(&h.a, id).unwrap();
            if matches!(
                receipt["status"].as_str(),
                Some("succeeded" | "failed" | "rejected" | "cancelled" | "timed_out")
            ) {
                break receipt;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(result["status"], "succeeded", "{result}");
    assert_eq!(result["artifact"]["state"], "complete");
    assert_eq!(result["result"]["id"], "fixture");
    assert_eq!(result["result"]["enabled"], false);
    h.finish().await;
}
