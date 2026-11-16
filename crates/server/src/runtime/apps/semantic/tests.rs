use super::*;
use crate::{
    auth::{Command, Reply},
    runtime::{
        Config, Server, ServerHandle, auth_command, lifecycle::ClientLease, panes::Operation,
    },
};
use sodashitsu_apps::{CallTarget, ConfigRequest};
use sodashitsu_extension_host::controller::ports::ActionDelivery;
use std::{
    os::unix::fs::{DirBuilderExt, PermissionsExt},
    path::PathBuf,
    time::Duration,
};
struct Fixture {
    server: ServerHandle,
    path: PathBuf,
    secret: Secret,
    token: Secret,
    lease: Option<ClientLease>,
    workspace: Id,
    pane: Id,
    instance: Id,
    key: ExtensionKey,
}
impl Fixture {
    async fn new() -> Self {
        Self::with_project(false).await
    }
    async fn with_project(requires_project: bool) -> Self {
        let path = std::env::temp_dir().join(format!("soda-app-semantic-{}", Id::new().unwrap()));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&path)
            .unwrap();
        let peer = path.join("peer.py");
        std::fs::write(&peer, include_str!("peer.py")).unwrap();
        let entry = json!({"schema_version":1,"extensions":[{"id":"peer","execution":{"kind":"native","program":"/usr/bin/python3","args":["-u",peer,path]},"main_view":{"title":"Protocol peer","display":"main","requires_project":requires_project},"views":[{"id":"details","title":"Details","targets":["tab"],"placements":["right"]}]}]});
        let config = path.join("extensions.json");
        std::fs::write(&config, serde_json::to_vec(&entry).unwrap()).unwrap();
        std::fs::set_permissions(config, std::fs::Permissions::from_mode(0o600)).unwrap();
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
        let registered = tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                if let Ok(bytes) = std::fs::read(path.join("registered.json")) {
                    if let Ok(v) = serde_json::from_slice::<Value>(&bytes) {
                        break v;
                    }
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        let key = ExtensionKey::parse(registered["initial"]["key"].as_str().unwrap()).unwrap();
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
        let workspace = Id::parse(made["workspace_id"].as_str().unwrap()).unwrap();
        let lease = server
            .shared
            .clients
            .register(&server.shared.auth, secret.clone())
            .unwrap();
        let grant = server
            .shared
            .clients
            .connection(&server.shared.auth, secret.clone(), lease.id())
            .unwrap();
        let caller = server.shared.apps.caller(secret.clone()).unwrap();
        if requires_project {
            let id = Id::new().unwrap();
            let request=ConfigRequest::from_value(json!({"operation_id":id,"expected_revision":server.shared.panes.source().current_with_revision().unwrap().1,"change":{"kind":"set_project","workspace_id":workspace,"project_dir":path}})).unwrap();
            server
                .shared
                .apps
                .change(caller.clone(), grant.clone(), request)
                .unwrap();
            tokio::time::timeout(Duration::from_secs(4), async {
                loop {
                    if server
                        .shared
                        .apps
                        .config_operation(&caller, &grant, id)
                        .unwrap()["status"]
                        == "succeeded"
                    {
                        break;
                    }
                    tokio::task::yield_now().await;
                }
            })
            .await
            .unwrap();
        }
        let catalog = server
            .shared
            .apps
            .catalog(&caller, &grant, workspace)
            .unwrap();
        let id = Id::new().unwrap();
        let request=ConfigRequest::from_value(json!({"operation_id":id,"expected_revision":catalog["source_revision"],"change":{"kind":"create","workspace_id":workspace,"selection":catalog["candidates"][0]["selection"]}})).unwrap();
        server
            .shared
            .apps
            .change(caller.clone(), grant.clone(), request)
            .unwrap();
        let result = tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let v = server
                    .shared
                    .apps
                    .config_operation(&caller, &grant, id)
                    .unwrap();
                if v["status"] == "succeeded" {
                    break v;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        let outcome = serde_json::from_str::<Value>(result["result_json"].as_str().unwrap())
            .unwrap()["outcome"]
            .clone();
        let pane = Id::parse(outcome["pane_id"].as_str().unwrap()).unwrap();
        let instance = Id::parse(outcome["instance_id"].as_str().unwrap()).unwrap();
        Self {
            server,
            path,
            secret,
            token,
            lease: Some(lease),
            workspace,
            pane,
            instance,
            key,
        }
    }
    fn caller(&self) -> CallerGrant {
        self.server.shared.apps.caller(self.secret.clone()).unwrap()
    }
    fn selector(&self) -> Selector {
        Selector::from_value(json!({"kind":"instance","id":self.instance,"instance_id":null}))
            .unwrap()
    }
    fn request(&self, name: &str, params: Value) -> CallRequest {
        CallRequest::from_value(json!({"call_id":Id::new().unwrap(),"extension_key":self.key.as_str(),"target":self.selector(),"operation":name,"params":params})).unwrap()
    }
    fn context(&self) -> Arc<RunContext> {
        self.server
            .shared
            .apps
            .state
            .lock()
            .unwrap()
            .contexts
            .values()
            .find(|c| c.app_declarations().key() == self.key.as_str())
            .unwrap()
            .clone()
    }
    fn client(&self) -> reqwest::Client {
        let _ = rustls::crypto::ring::default_provider().install_default();
        reqwest::Client::builder()
            .no_proxy()
            .retry(reqwest::retry::never())
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap()
    }
    async fn post(&self, method: &str, body: Value) -> (reqwest::StatusCode, Value) {
        let response = self
            .client()
            .post(format!(
                "{}/api/v1/plugin-operations/{method}",
                self.server.url()
            ))
            .header(
                "cookie",
                format!("soda_rust_session={}", self.secret.expose()),
            )
            .json(&body)
            .send()
            .await
            .unwrap();
        let status = response.status();
        (status, response.json().await.unwrap())
    }
    async fn wait(&self, id: Id) -> Value {
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let value = self.server.shared.apps.journal.test_value(id);
                if matches!(
                    value["status"].as_str(),
                    Some("succeeded" | "rejected" | "uncertain")
                ) {
                    break value;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap_or_else(|_| self.server.shared.apps.journal.test_value(id))
    }
    fn target(&self) -> CallTarget {
        let v = self
            .server
            .shared
            .apps
            .list_operations(&self.caller(), &self.key, &self.selector())
            .unwrap();
        CallTarget::from_value(v["target"].clone()).unwrap()
    }
    async fn config(&self, change: Value) -> Value {
        let grant = self
            .server
            .shared
            .clients
            .connection(
                &self.server.shared.auth,
                self.secret.clone(),
                self.lease.as_ref().unwrap().id(),
            )
            .unwrap();
        let request=ConfigRequest::from_value(json!({"operation_id":Id::new().unwrap(),"expected_revision":self.server.shared.panes.source().current_with_revision().unwrap().1,"change":change})).unwrap();
        let id = request.operation_id();
        self.server
            .shared
            .apps
            .change(self.caller(), grant, request)
            .unwrap();
        self.wait(id).await
    }
    fn display(&self, name: &str) -> Value {
        let request=sodashitsu_extension_host::request::parse_request(&json!({"id":"face","method":"display.set","params":{"paneId":self.pane,"name":name,"kind":"panel","format":"text","content":"private app body"}}).to_string()).unwrap();
        self.server
            .shared
            .displays
            .handle(&self.context(), &request)
            .unwrap()
            .unwrap()["display"]
            .clone()
    }
    fn displays(&self) -> Value {
        let request = sodashitsu_extension_host::request::parse_request(
            &json!({"id":"list","method":"display.list","params":{"paneId":self.pane}}).to_string(),
        )
        .unwrap();
        self.server
            .shared
            .displays
            .handle(&self.context(), &request)
            .unwrap()
            .unwrap()["displays"]
            .clone()
    }
    async fn finish(mut self) {
        drop(self.lease.take());
        assert!(self.server.shutdown().await.unwrap().complete);
        std::fs::remove_dir_all(self.path).unwrap();
    }
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_ndjson_register_http_call_and_author_result_preserve_u64_without_any_screen() {
    let mut f = Fixture::new().await;
    let registered: Value =
        serde_json::from_slice(&std::fs::read(f.path.join("registered.json")).unwrap()).unwrap();
    drop(f.lease.take());
    let scoped = f
        .server
        .shared
        .apps
        .list_operations(
            &f.caller(),
            &f.key,
            &Selector::from_value(json!({"kind":"workspace","id":f.workspace,"instance_id":null}))
                .unwrap(),
        )
        .unwrap();
    let (status, list) = f
        .post(
            "list",
            json!({"extension_key":f.key.as_str(),"target":f.selector()}),
        )
        .await;
    let request = f.request("echo", json!({"n":u64::MAX}));
    let id = request.call_id();
    let (accepted, _) = f
        .post("call", serde_json::to_value(&request).unwrap())
        .await;
    let result = f.wait(id).await;
    let (read_status, read) = f.post("operation", json!({"operation_id":id})).await;
    let (replayed, known) = f
        .post("call", serde_json::to_value(&request).unwrap())
        .await;
    let calls: Value =
        serde_json::from_slice(&std::fs::read(f.path.join("calls.json")).unwrap()).unwrap();
    f.finish().await;
    assert_eq!(registered["initial"]["key"], registered["same"]["key"]);
    assert_eq!(
        registered["initial"]["version"],
        registered["same"]["version"]
    );
    assert_eq!(registered["same"]["changed"], false);
    assert_eq!(status, 200);
    assert_eq!(scoped["target"], list["target"]);
    assert_eq!(accepted, 202);
    assert_eq!(read_status, 200);
    assert_eq!(replayed, 202);
    assert_eq!(read, result);
    assert_eq!(known, result);
    assert_eq!(result["status"], "succeeded");
    assert_eq!(result["effect"], "enqueued");
    let value: Value = serde_json::from_str(result["result_json"].as_str().unwrap()).unwrap();
    assert_eq!(value["echo"]["n"].as_u64(), Some(u64::MAX));
    let schema: Value =
        serde_json::from_str(list["operations"][0]["input_schema_json"].as_str().unwrap()).unwrap();
    assert_eq!(schema["const"].as_u64(), Some(u64::MAX));
    assert_eq!(calls.as_array().unwrap().len(), 1);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_register_replacement_keeps_sent_old_version_and_author_failure_keeps_enqueued_effect()
 {
    let f = Fixture::new().await;
    let before = f.target();
    let request = f.request("replace", json!({}));
    let id = request.call_id();
    f.server
        .shared
        .apps
        .semantic_call(f.caller(), request)
        .unwrap();
    let result = f.wait(id).await;
    let replacement: Value =
        serde_json::from_slice(&std::fs::read(f.path.join("replacement.json")).unwrap()).unwrap();
    let after = f.target();
    let failure = f.request("fail", json!({}));
    let failed = failure.call_id();
    f.server
        .shared
        .apps
        .semantic_call(f.caller(), failure)
        .unwrap();
    let failure = f.wait(failed).await;
    let unavailable = f
        .server
        .shared
        .apps
        .semantic_call(f.caller(), f.request("replace", json!({})));
    f.finish().await;
    assert_ne!(before.registration_version(), after.registration_version());
    assert_eq!(replacement["version"], json!(after.registration_version()));
    assert_eq!(result["status"], "succeeded");
    assert_eq!(result["effect"], "enqueued");
    assert_eq!(failure["status"], "rejected");
    assert_eq!(failure["effect"], "enqueued");
    assert_eq!(failure["author_error"], "author error\nplain text");
    assert!(matches!(unavailable, Err(Error::NotFound)));
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn provider_guard_contract_retries_full_once_then_forbids_duplicate_send_and_early_result() {
    let f = Fixture::new().await;
    let target = f.target();
    let context = f.context();
    let request = f.request("hold", json!({}));
    let id = request.call_id();
    accepted_contract(
        f.server.shared.apps.journal.reserve(
            f.caller(),
            Intent::Call(Arc::new(request)),
            Some(target.clone()),
        ),
        id,
    );
    let early = f.server.shared.apps.author_result(
        &context,
        sodashitsu_apps::AuthorResult::from_value(json!({"call_id":id,"ok":true,"result":null}))
            .unwrap(),
    );
    let mut attempts = 0;
    let full = context
        .authority
        .with_pane(&f.pane.to_string(), || {
            f.server
                .shared
                .apps
                .send_app_call(&context, id, &target, &mut || {
                    attempts += 1;
                    ActionDelivery::Full
                })
        })
        .unwrap();
    let queued = f.server.shared.apps.journal.test_value(id);
    let sent = context
        .authority
        .with_pane(&f.pane.to_string(), || {
            f.server
                .shared
                .apps
                .send_app_call(&context, id, &target, &mut || {
                    attempts += 1;
                    ActionDelivery::Accepted
                })
        })
        .unwrap();
    let duplicate = context
        .authority
        .with_pane(&f.pane.to_string(), || {
            f.server
                .shared
                .apps
                .send_app_call(&context, id, &target, &mut || {
                    attempts += 1;
                    ActionDelivery::Accepted
                })
        })
        .unwrap();
    let result = sodashitsu_apps::AuthorResult::from_value(
        json!({"call_id":id,"ok":true,"result":{"n":u64::MAX}}),
    )
    .unwrap();
    let complete = f.server.shared.apps.author_result(&context, result.clone());
    let repeated = f.server.shared.apps.author_result(&context, result);
    f.finish().await;
    assert!(early.is_err());
    assert_eq!(full, ActionDelivery::Full);
    assert_eq!(queued["status"], "queued");
    assert_eq!(queued["effect"], "none");
    assert_eq!(sent, ActionDelivery::Accepted);
    assert_eq!(duplicate, ActionDelivery::Stale);
    assert_eq!(attempts, 2);
    assert!(complete.is_ok());
    assert!(repeated.is_err());
}
fn accepted_contract(reservation: Result<Reservation>, id: Id) {
    assert!(matches!(reservation.unwrap(),Reservation::New(actual)if actual==id));
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn provider_guard_contract_rejects_closed_binding_before_any_transport_attempt() {
    let f = Fixture::new().await;
    let target = f.target();
    let context = f.context();
    let request = f.request("hold", json!({}));
    let id = request.call_id();
    accepted_contract(
        f.server.shared.apps.journal.reserve(
            f.caller(),
            Intent::Call(Arc::new(request)),
            Some(target.clone()),
        ),
        id,
    );
    let lease = f.lease.as_ref().unwrap();
    let grant = f
        .server
        .shared
        .clients
        .connection(&f.server.shared.auth, f.secret.clone(), lease.id())
        .unwrap();
    let config=ConfigRequest::from_value(json!({"operation_id":Id::new().unwrap(),"expected_revision":f.server.shared.panes.source().current_with_revision().unwrap().1,"change":{"kind":"close_pane","pane_id":f.pane}})).unwrap();
    let op = config.operation_id();
    f.server
        .shared
        .apps
        .change(f.caller(), grant.clone(), config)
        .unwrap();
    tokio::time::timeout(Duration::from_secs(4), async {
        loop {
            if f.server
                .shared
                .apps
                .config_operation(&f.caller(), &grant, op)
                .unwrap()["status"]
                == "succeeded"
            {
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let mut attempts = 0;
    let guarded = context
        .authority
        .with_run(|| {
            f.server
                .shared
                .apps
                .send_app_call(&context, id, &target, &mut || {
                    attempts += 1;
                    ActionDelivery::Accepted
                })
        })
        .unwrap();
    f.server.shared.apps.app_not_sent(&context, id, &target);
    let result = f.server.shared.apps.journal.test_value(id);
    f.finish().await;
    assert_eq!(guarded, ActionDelivery::Stale);
    assert_eq!(attempts, 0);
    assert_eq!(result["status"], "rejected");
    assert_eq!(result["effect"], "none");
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn provider_guard_contract_checks_real_session_revocation_on_each_unsent_attempt() {
    let f = Fixture::new().await;
    let context = f.context();
    let target = f.target();
    let request = f.request("hold", json!({}));
    let id = request.call_id();
    accepted_contract(
        f.server.shared.apps.journal.reserve(
            f.caller(),
            Intent::Call(Arc::new(request)),
            Some(target.clone()),
        ),
        id,
    );
    auth_command(
        &f.server.shared.auth,
        Command::Logout {
            session_id: f.secret.clone(),
        },
    )
    .await
    .unwrap();
    let mut attempts = 0;
    let delivered = context
        .authority
        .with_pane(&f.pane.to_string(), || {
            f.server
                .shared
                .apps
                .send_app_call(&context, id, &target, &mut || {
                    attempts += 1;
                    ActionDelivery::Accepted
                })
        })
        .unwrap();
    f.server.shared.apps.app_not_sent(&context, id, &target);
    let result = f.server.shared.apps.journal.test_value(id);
    f.finish().await;
    assert_eq!(delivered, ActionDelivery::Stale);
    assert_eq!(attempts, 0);
    assert_eq!(result["effect"], "none");
    assert_eq!(result["status"], "rejected");
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_register_replacement_rejects_unsent_contract_call_but_keeps_actual_sent_call_pending()
 {
    let f = Fixture::new().await;
    let context = f.context();
    let target = f.target();
    let request = f.request("hold", json!({}));
    let queued = request.call_id();
    accepted_contract(
        f.server.shared.apps.journal.reserve(
            f.caller(),
            Intent::Call(Arc::new(request)),
            Some(target.clone()),
        ),
        queued,
    );
    let held = f.request("hold", json!({}));
    let sent = held.call_id();
    f.server
        .shared
        .apps
        .semantic_call(f.caller(), held)
        .unwrap();
    tokio::time::timeout(Duration::from_secs(4), async {
        while f.server.shared.apps.journal.test_value(sent)["status"] != "running" {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let replace = f.request("replace", json!({}));
    let replaced = replace.call_id();
    f.server
        .shared
        .apps
        .semantic_call(f.caller(), replace)
        .unwrap();
    let replacement = f.wait(replaced).await;
    let unsent = f.server.shared.apps.journal.test_value(queued);
    let pending = f.server.shared.apps.journal.test_value(sent);
    let completed = f.server.shared.apps.author_result(
        &context,
        sodashitsu_apps::AuthorResult::from_value(json!({"call_id":sent,"ok":true,"result":null}))
            .unwrap(),
    );
    let finished = f.server.shared.apps.journal.test_value(sent);
    f.finish().await;
    assert_eq!(replacement["status"], "succeeded");
    assert_eq!(unsent["status"], "rejected");
    assert_eq!(unsent["effect"], "none");
    assert_eq!(unsent["error"], "registration_changed");
    assert_eq!(pending["status"], "running");
    assert_eq!(pending["effect"], "enqueued");
    assert!(completed.is_ok());
    assert_eq!(finished["status"], "succeeded");
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn provider_guard_contract_rejects_wrong_registration_version_and_unpublished_operation() {
    let f = Fixture::new().await;
    let context = f.context();
    let current = f.target();
    let mut attempts = 0;
    let mut outcomes = Vec::new();
    for wrong_version in [true, false] {
        let mut target = serde_json::to_value(&current).unwrap();
        if wrong_version {
            target["registration_version"] = json!(Id::new().unwrap());
        }
        let target = CallTarget::from_value(target).unwrap();
        let request = f.request(
            if wrong_version { "hold" } else { "unpublished" },
            json!({}),
        );
        let id = request.call_id();
        accepted_contract(
            f.server.shared.apps.journal.reserve(
                f.caller(),
                Intent::Call(Arc::new(request)),
                Some(target.clone()),
            ),
            id,
        );
        let delivery = context
            .authority
            .with_pane(&f.pane.to_string(), || {
                f.server
                    .shared
                    .apps
                    .send_app_call(&context, id, &target, &mut || {
                        attempts += 1;
                        ActionDelivery::Accepted
                    })
            })
            .unwrap();
        f.server.shared.apps.app_not_sent(&context, id, &target);
        outcomes.push(delivery);
    }
    f.finish().await;
    assert_eq!(attempts, 0);
    assert!(outcomes.into_iter().all(|v| v == ActionDelivery::Stale));
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn tab_view_reanchor_keeps_instance_but_never_retargets_an_accepted_contract_call() {
    let f = Fixture::new().await;
    let context = f.context();
    let before = f.server.shared.panes.current().unwrap();
    let tab = before.snapshot().workspaces[0]
        .tabs
        .iter()
        .find(|t| t.panes.iter().any(|p| p.id == f.pane.as_uuid()))
        .unwrap()
        .id;
    f.server
        .shared
        .panes
        .call(
            f.secret.clone(),
            Operation::Edit(sodashitsu_domain::Edit::SplitPane {
                pane_id: f.pane.as_uuid(),
                direction: sodashitsu_domain::Direction::Right,
                ratio: 0.5,
                cwd: f.path.to_str().unwrap().into(),
                shell: "/bin/cat".into(),
            }),
        )
        .await
        .unwrap();
    let grant = f
        .server
        .shared
        .clients
        .connection(
            &f.server.shared.auth,
            f.secret.clone(),
            f.lease.as_ref().unwrap().id(),
        )
        .unwrap();
    let catalog = f
        .server
        .shared
        .apps
        .catalog(&f.caller(), &grant, f.workspace)
        .unwrap();
    let added=f.config(json!({"kind":"add_view","tab_id":tab,"pane_id":f.pane,"view_id":"details","target":"tab","placement":"right","selection":catalog["candidates"][0]["selection"]})).await;
    let result: Value = serde_json::from_str(added["result_json"].as_str().unwrap()).unwrap();
    let instance = Id::parse(result["outcome"]["instance_id"].as_str().unwrap()).unwrap();
    let selector =
        Selector::from_value(json!({"kind":"instance","id":instance,"instance_id":null})).unwrap();
    let listed = f
        .server
        .shared
        .apps
        .list_operations(&f.caller(), &f.key, &selector)
        .unwrap();
    let target = CallTarget::from_value(listed["target"].clone()).unwrap();
    let request=CallRequest::from_value(json!({"call_id":Id::new().unwrap(),"extension_key":f.key.as_str(),"target":selector,"operation":"hold","params":{}})).unwrap();
    let id = request.call_id();
    accepted_contract(
        f.server.shared.apps.journal.reserve(
            f.caller(),
            Intent::Call(Arc::new(request)),
            Some(target.clone()),
        ),
        id,
    );
    let closed = f
        .config(json!({"kind":"close_pane","pane_id":f.pane}))
        .await;
    let after = f.server.shared.panes.current().unwrap();
    let view = after
        .snapshot()
        .workspaces
        .iter()
        .flat_map(|w| &w.tabs)
        .flat_map(|t| &t.views)
        .find(|v| v.id == instance.as_uuid())
        .unwrap();
    let anchor = view.pane_id;
    let mut attempts = 0;
    let delivery = context
        .authority
        .with_run(|| {
            f.server
                .shared
                .apps
                .send_app_call(&context, id, &target, &mut || {
                    attempts += 1;
                    ActionDelivery::Accepted
                })
        })
        .unwrap();
    f.server.shared.apps.app_not_sent(&context, id, &target);
    f.finish().await;
    assert_eq!(closed["status"], "succeeded");
    assert_ne!(anchor, target.pane_id().as_uuid());
    assert_eq!(target.instance_id(), instance);
    assert_eq!(attempts, 0);
    assert_eq!(delivery, ActionDelivery::Stale);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn provider_guard_contract_foreign_actual_run_cannot_complete_another_run_pending_call() {
    let f = Fixture::new().await;
    let other_root = f.path.join("foreign");
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&other_root)
        .unwrap();
    let config_path = f.path.join("extensions.json");
    let mut config: Value = serde_json::from_slice(&std::fs::read(&config_path).unwrap()).unwrap();
    config["extensions"].as_array_mut().unwrap().push(json!({"id":"foreign","execution":{"kind":"native","program":"/usr/bin/python3","args":["-u",f.path.join("peer.py"),other_root]},"main_view":{"title":"Other author","display":"main"}}));
    std::fs::write(config_path, serde_json::to_vec(&config).unwrap()).unwrap();
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            match f
                .server
                .shared
                .extensions
                .call(
                    f.secret.clone(),
                    crate::runtime::extensions::Operation::Reload,
                )
                .await
            {
                Ok(_) => break,
                Err(Error::Busy) => tokio::task::yield_now().await,
                Err(e) => panic!("fixture reload: {e}"),
            }
        }
    })
    .await
    .unwrap();
    let registered = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if let Ok(bytes) = std::fs::read(other_root.join("registered.json")) {
                if let Ok(value) = serde_json::from_slice::<Value>(&bytes) {
                    break value;
                }
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let other_key = registered["initial"]["key"].as_str().unwrap();
    let foreign = f
        .server
        .shared
        .apps
        .state
        .lock()
        .unwrap()
        .contexts
        .values()
        .find(|c| c.app_declarations().key() == other_key)
        .unwrap()
        .clone();
    let own = f.context();
    let request = f.request("hold", json!({}));
    let id = request.call_id();
    f.server
        .shared
        .apps
        .semantic_call(f.caller(), request)
        .unwrap();
    tokio::time::timeout(Duration::from_secs(4), async {
        while f.server.shared.apps.journal.test_value(id)["status"] != "running" {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let response = sodashitsu_apps::AuthorResult::from_value(
        json!({"call_id":id,"ok":true,"result":{"owner":"foreign"}}),
    )
    .unwrap();
    let denied = f.server.shared.apps.author_result(&foreign, response);
    let pending = f.server.shared.apps.journal.test_value(id);
    let accepted = f.server.shared.apps.author_result(
        &own,
        sodashitsu_apps::AuthorResult::from_value(
            json!({"call_id":id,"ok":true,"result":{"owner":"actual"}}),
        )
        .unwrap(),
    );
    let finished = f.server.shared.apps.journal.test_value(id);
    f.finish().await;
    assert!(denied.is_err());
    assert_eq!(pending["status"], "running");
    assert_eq!(pending["effect"], "enqueued");
    assert!(accepted.is_ok());
    assert_eq!(finished["status"], "succeeded");
    assert_eq!(
        serde_json::from_str::<Value>(finished["result_json"].as_str().unwrap()).unwrap()["owner"],
        "actual"
    );
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn lifecycle_source_owner_settles_actual_sent_call_on_target_close_without_waiting_for_deadline()
 {
    let f = Fixture::new().await;
    let context = f.context();
    let call = f.request("hold", json!({}));
    let id = call.call_id();
    f.server
        .shared
        .apps
        .semantic_call(f.caller(), call)
        .unwrap();
    tokio::time::timeout(Duration::from_secs(4), async {
        while f.server.shared.apps.journal.test_value(id)["status"] != "running" {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let closed = f
        .config(json!({"kind":"close_pane","pane_id":f.pane}))
        .await;
    let result = f.wait(id).await;
    let late = f.server.shared.apps.author_result(
        &context,
        sodashitsu_apps::AuthorResult::from_value(json!({"call_id":id,"ok":true,"result":null}))
            .unwrap(),
    );
    f.finish().await;
    assert_eq!(closed["status"], "succeeded");
    assert_eq!(result["status"], "uncertain");
    assert_eq!(result["effect"], "enqueued");
    assert_eq!(result["error"], "target_changed");
    assert!(late.is_err());
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn lifecycle_source_owner_settles_queued_contract_call_when_binding_is_removed() {
    let f = Fixture::new().await;
    let target = f.target();
    let request = f.request("hold", json!({}));
    let id = request.call_id();
    accepted_contract(
        f.server.shared.apps.journal.reserve(
            f.caller(),
            Intent::Call(Arc::new(request)),
            Some(target),
        ),
        id,
    );
    let closed = f
        .config(json!({"kind":"close_pane","pane_id":f.pane}))
        .await;
    let result = f.wait(id).await;
    f.finish().await;
    assert_eq!(closed["status"], "succeeded");
    assert_eq!(result["status"], "rejected");
    assert_eq!(result["effect"], "none");
    assert_eq!(result["error"], "target_changed");
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn lifecycle_removed_view_retires_its_actual_display_model_frame_and_body_without_closing_ordinary_face()
 {
    let f = Fixture::new().await;
    let document = f.server.shared.panes.current().unwrap();
    let tab = document.snapshot().workspaces[0]
        .tabs
        .iter()
        .find(|t| t.panes.iter().any(|p| p.id == f.pane.as_uuid()))
        .unwrap()
        .id;
    let grant = f
        .server
        .shared
        .clients
        .connection(
            &f.server.shared.auth,
            f.secret.clone(),
            f.lease.as_ref().unwrap().id(),
        )
        .unwrap();
    let catalog = f
        .server
        .shared
        .apps
        .catalog(&f.caller(), &grant, f.workspace)
        .unwrap();
    let added=f.config(json!({"kind":"add_view","tab_id":tab,"pane_id":f.pane,"view_id":"details","target":"tab","placement":"right","selection":catalog["candidates"][0]["selection"]})).await;
    let result: Value = serde_json::from_str(added["result_json"].as_str().unwrap()).unwrap();
    let instance = Id::parse(result["outcome"]["instance_id"].as_str().unwrap()).unwrap();
    let name = instance.as_uuid().simple().to_string();
    let meta = f.display(&name);
    f.display("ordinary");
    let references_before = f.server.shared.displays.app_face_references();
    let view = f.server.shared.displays.attach_view(grant.clone()).unwrap();
    let sub=view.subscribe(&json!({"pane_ids":[f.pane],"capabilities":{"panel":true,"band":false,"actions":false,"script_html":false,"collapse":false}})).unwrap();
    let ready=view.frame(&json!({"subscription":sub,"pane_id":f.pane,"id":meta["id"],"version":meta["version"],"state":"ready"})).unwrap();
    let target = sodashitsu_display::Target::new(
        sodashitsu_display::Id::parse(&f.pane.to_string()).unwrap(),
        sodashitsu_display::Id::parse(meta["id"].as_str().unwrap()).unwrap(),
        sodashitsu_display::Id::parse(meta["version"].as_str().unwrap()).unwrap(),
    );
    let body = f.server.shared.displays.content(grant, target).unwrap();
    let removed = f
        .config(json!({"kind":"remove_view","instance_id":instance}))
        .await;
    let listed = tokio::time::timeout(Duration::from_secs(4), async {
        loop {
            let list = f.displays();
            if !list.as_array().unwrap().iter().any(|v| v["name"] == name) {
                break list;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap_or_else(|_| f.displays());
    let still_ready=view.frame(&json!({"subscription":sub,"pane_id":f.pane,"id":meta["id"],"version":meta["version"],"state":"closed"})).unwrap();
    let stale_body = axum::body::to_bytes(body.into_body(), 1024).await;
    let references_after = f.server.shared.displays.app_face_references();
    drop(view);
    f.finish().await;
    assert!(ready);
    assert_eq!(references_before, 1);
    assert_eq!(references_after, 0);
    assert_eq!(removed["status"], "succeeded");
    assert_eq!(listed.as_array().unwrap().len(), 1);
    assert_eq!(listed[0]["name"], "ordinary");
    assert!(!still_ready);
    assert!(stale_body.is_err());
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn lifecycle_project_requirement_revokes_main_face_and_sent_call_while_ordinary_face_and_run_remain()
 {
    let f = Fixture::with_project(true).await;
    let before = f.context().authority.run_id().as_str().to_owned();
    f.display("main");
    f.display("ordinary");
    let request = f.request("hold", json!({}));
    let id = request.call_id();
    f.server
        .shared
        .apps
        .semantic_call(f.caller(), request)
        .unwrap();
    tokio::time::timeout(Duration::from_secs(4), async {
        while f.server.shared.apps.journal.test_value(id)["status"] != "running" {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let changed = f
        .config(json!({"kind":"set_project","workspace_id":f.workspace,"project_dir":null}))
        .await;
    let result = f.wait(id).await;
    let faces = tokio::time::timeout(Duration::from_secs(4), async {
        loop {
            let faces = f.displays();
            if !faces
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v["name"] == "main")
            {
                break faces;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap_or_else(|_| f.displays());
    let after = f.context().authority.run_id().as_str().to_owned();
    f.finish().await;
    assert_eq!(changed["status"], "succeeded");
    assert_eq!(result["status"], "uncertain");
    assert_eq!(result["effect"], "enqueued");
    assert_eq!(result["error"], "target_changed");
    assert_eq!(faces.as_array().unwrap().len(), 1);
    assert_eq!(faces[0]["name"], "ordinary");
    assert_eq!(before, after);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn lifecycle_shutdown_joins_owners_and_releases_broker_and_display_without_a_strong_cycle() {
    let f = Fixture::new().await;
    let broker = Arc::downgrade(&f.server.shared.apps);
    let display = Arc::downgrade(&f.server.shared.displays);
    f.finish().await;
    let released = tokio::time::timeout(Duration::from_secs(2), async {
        while broker.upgrade().is_some() || display.upgrade().is_some() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .is_ok();
    assert!(released);
}

mod http_tests;
