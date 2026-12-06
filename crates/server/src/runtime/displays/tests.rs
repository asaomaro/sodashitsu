use super::*;
use crate::runtime::extensions::ScreenPorts;
use sodashitsu_domain::{Snapshot, Workspace as DomainWorkspace};
use sodashitsu_extension_host::{
    controller::{
        Controller, Options,
        ports::{Features, HandlerFuture, Ports},
    },
    request::{Request, parse_request},
};
use std::{
    os::unix::fs::PermissionsExt,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

struct TestClock {
    mono: AtomicU64,
    reads: AtomicU64,
}
impl TestClock {
    fn new() -> Self {
        Self {
            mono: AtomicU64::new(0),
            reads: AtomicU64::new(0),
        }
    }
}
impl Clock for TestClock {
    fn monotonic_ms(&self) -> u64 {
        self.reads.fetch_add(1, Ordering::SeqCst);
        self.mono.load(Ordering::SeqCst)
    }
    fn utc_ms(&self) -> u64 {
        10_000 + self.mono.load(Ordering::SeqCst)
    }
}
struct Capture {
    ports: ScreenPorts,
    contexts: tokio::sync::mpsc::Sender<RunContext>,
}
impl Ports for Capture {
    fn features(&self, c: &RunContext) -> Business<Features> {
        let result = self.ports.features(c)?;
        let _ = self.contexts.try_send(c.clone());
        Ok(result)
    }
    fn handle<'a>(&'a self, c: &'a RunContext, r: &'a Request) -> HandlerFuture<'a> {
        self.ports.handle(c, r)
    }
    fn stopped(&self, c: &RunContext) {
        self.ports.stopped(c);
    }
    fn owned_panes(&self, c: &RunContext) -> Vec<String> {
        self.ports.owned_panes(c)
    }
    fn close_owned(&self, c: &RunContext, pane: &str) {
        self.ports.close_owned(c, pane);
    }
    fn send_owned_action(
        &self,
        c: &RunContext,
        target: Target,
        send: &mut dyn FnMut() -> ActionDelivery,
    ) -> ActionDelivery {
        self.ports.send_owned_action(c, target, send)
    }
    fn is_screen(&self, client: &str) -> bool {
        self.ports.is_screen(client)
    }
}
struct Fixture {
    path: PathBuf,
    clients: Arc<Clients>,
    broker: Arc<Broker>,
    controller: Controller,
    contexts: Vec<RunContext>,
    pane: Id,
    clock: Arc<TestClock>,
}
impl Fixture {
    async fn new() -> Self {
        Self::with_project(false).await
    }
    async fn with_project(project: bool) -> Self {
        let path = std::env::temp_dir().join(format!(
            "soda-display-broker-{}",
            sodashitsu_domain::new_id().unwrap()
        ));
        std::fs::create_dir(&path).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
        let entries:Vec<_>=(0..2).map(|n|json!({"id":format!("fixture{n}"),"allow":["script-html"],"execution":{"kind":"native","program":"/bin/sleep","args":["60"]}})).collect();
        let config = path.join("extensions.json");
        std::fs::write(
            &config,
            json!({"schema_version":1,"extensions":entries}).to_string(),
        )
        .unwrap();
        std::fs::set_permissions(config, std::fs::Permissions::from_mode(0o600)).unwrap();
        let mut workspace =
            DomainWorkspace::single(path.to_str().unwrap().into(), "/bin/sh".into()).unwrap();
        if project {
            workspace.project_dir = Some(path.to_str().unwrap().into());
        }
        let pane = Id::from_uuid(workspace.tabs[0].panes[0].id).unwrap();
        let mut snapshot = Snapshot::empty(0);
        snapshot.workspaces.push(workspace);
        let source = Source::new(Arc::new(
            sodashitsu_domain::SessionDocument::new(snapshot).unwrap(),
        ));
        let clients = Clients::new();
        let clock = Arc::new(TestClock::new());
        let broker = Broker::new(source.clone(), clients.clone(), clock.clone()).unwrap();
        let (send, mut receive) = tokio::sync::mpsc::channel(2);
        let ports = Arc::new(Capture {
            ports: ScreenPorts::new(clients.clone(), broker.clone(), None).unwrap(),
            contexts: send,
        });
        assert!(!ports.is_screen("screen"));
        let mut options = Options::new(path.clone(), path.clone(), path.clone());
        options.clock = clock.clone();
        let controller = Controller::with_ports(options, ports).unwrap();
        broker.bind(controller.link()).unwrap();
        source.bind_scope(controller.link()).unwrap();
        controller.start().await.unwrap();
        let mut contexts = Vec::new();
        tokio::time::timeout(Duration::from_secs(5), async {
            while contexts.len() < 2 {
                let context = receive.recv().await.unwrap();
                if !contexts
                    .iter()
                    .any(|c: &RunContext| c.authority.run_id() == context.authority.run_id())
                {
                    contexts.push(context);
                }
            }
        })
        .await
        .unwrap();
        Self {
            path,
            clients,
            broker,
            controller,
            contexts,
            pane,
            clock,
        }
    }
    fn request(&self, owner: usize, method: &str, params: Value) -> Business<Value> {
        let request =
            parse_request(&json!({"id":1,"method":method,"params":params}).to_string()).unwrap();
        self.broker
            .handle(&self.contexts[owner], &request)
            .map(|value| value.unwrap())
    }
    fn set(&self, owner: usize, name: &str, format: &str, extra: Value) -> Business<Value> {
        let mut params = json!({"paneId":self.pane,"name":name,"kind":"panel","format":format,"content":"private-content"});
        params
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        self.request(owner, "display.set", params)
    }
    async fn finish(self) {
        self.clients.stop();
        assert!(self.controller.stop().await.complete);
        self.broker.wait_stopped().await.unwrap();
        drop(self.controller);
        drop(self.broker);
        std::fs::remove_dir_all(self.path).unwrap();
    }
}
fn target(value: &Value) -> Target {
    let value = &value["display"];
    Target::from_value(
        &json!({"pane_id":value["pane_id"],"id":value["id"],"version":value["version"]}),
    )
    .unwrap()
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn current_crud_is_owned_and_only_real_implemented_methods_are_advertised() {
    let f = Fixture::new().await;
    let first = f.set(0, "status", "text", json!({})).unwrap();
    let first_target = target(&first);
    assert_eq!(first["renderers"]["panel"], 0);
    assert!(!first.to_string().contains("private-content"));
    assert_eq!(
        f.set(1, "status", "text", json!({})).unwrap_err().code,
        "conflict"
    );
    let own = f
        .request(0, "display.list", json!({"paneId":f.pane}))
        .unwrap();
    assert_eq!(own["displays"].as_array().unwrap().len(), 1);
    assert!(
        f.request(1, "display.list", json!({"paneId":f.pane}))
            .unwrap()["displays"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert!(
        f.request(1, "display.close", json!({"paneId":f.pane,"all":true}))
            .unwrap()["closed"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    let second = f
        .set(0, "status", "html", json!({"content":"<b>new</b>"}))
        .unwrap();
    assert_eq!(target(&second).id(), first_target.id());
    assert_ne!(target(&second).version(), first_target.version());
    let features = f
        .broker
        .features(
            &sodashitsu_extension_host::controller::ports::NoServices::new().unwrap(),
            &f.contexts[0],
        )
        .unwrap();
    assert!(features.methods.contains(&"display.set".to_owned()));
    assert!(features.methods.contains(&"display.send".to_owned()));
    assert!(features.display["limits"].get("waitMaxMs").is_none());
    let closed = f
        .request(0, "display.close", json!({"paneId":f.pane,"name":"status"}))
        .unwrap();
    assert_eq!(closed["closed"], json!(["status"]));
    assert!(f.broker.state.lock().unwrap().targets.is_empty());
    f.finish().await;
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_authority_and_current_version_guard_the_final_action_callback() {
    let f = Fixture::new().await;
    let first = f.set(0, "status", "text", json!({})).unwrap();
    let first_target = target(&first);
    let mut calls = 0;
    let delivery = f.contexts[0]
        .authority
        .with_pane(&f.pane.to_string(), || {
            f.broker
                .send_owned_action(&f.contexts[0], first_target, &mut || {
                    calls += 1;
                    ActionDelivery::Accepted
                })
        })
        .unwrap();
    assert_eq!(delivery, ActionDelivery::Accepted);
    assert_eq!(calls, 1);
    f.set(0, "status", "text", json!({})).unwrap();
    let stale = f
        .broker
        .send_owned_action(&f.contexts[0], first_target, &mut || {
            calls += 1;
            ActionDelivery::Accepted
        });
    let current = target(&f.set(0, "status", "text", json!({})).unwrap());
    let foreign = f
        .broker
        .send_owned_action(&f.contexts[1], current, &mut || {
            calls += 1;
            ActionDelivery::Accepted
        });
    f.clients.stop();
    let stopped = f
        .broker
        .send_owned_action(&f.contexts[0], current, &mut || {
            calls += 1;
            ActionDelivery::Accepted
        });
    f.finish().await;
    assert_eq!(stale, ActionDelivery::Stale);
    assert_eq!(foreign, ActionDelivery::Stale);
    assert_eq!(stopped, ActionDelivery::Stale);
    assert_eq!(calls, 1);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ttl_and_run_stop_release_model_indices_and_run_owned_contexts() {
    let f = Fixture::new().await;
    f.set(0, "ttl", "text", json!({"ttlMs":1000})).unwrap();
    f.set(1, "keep", "text", json!({})).unwrap();
    f.clock.mono.store(1000, Ordering::SeqCst);
    f.broker.wake.notify_one();
    tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            if f.broker.state.lock().unwrap().model.usage().displays == 1 {
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let (ttl_indices, ttl_contexts) = {
        let state = f.broker.state.lock().unwrap();
        (state.targets.len(), state.contexts.len())
    };
    assert!(f.controller.stop().await.complete);
    let (displays, indices, contexts) = {
        let state = f.broker.state.lock().unwrap();
        (
            state.model.usage().displays,
            state.targets.len(),
            state.contexts.len(),
        )
    };
    let rejected = f.set(0, "late", "text", json!({})).is_err();
    f.finish().await;
    assert_eq!(ttl_indices, 1);
    assert_eq!(ttl_contexts, 2);
    assert_eq!(displays, 0);
    assert_eq!(indices, 0);
    assert_eq!(contexts, 0);
    assert!(rejected, "stopped Authority admitted a new display");
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn script_policy_defaults_to_denial_and_guard_rejects_removed_script_targets() {
    let f = Fixture::new().await;
    assert_eq!(
        f.set(0, "script", "script-html", json!({}))
            .unwrap_err()
            .code,
        "script_disabled"
    );
    {
        f.broker
            .state
            .lock()
            .unwrap()
            .model
            .set_script_policy(true, Now::new(0, 10000).unwrap())
            .unwrap();
    }
    let script = target(&f.set(0, "script", "script-html", json!({})).unwrap());
    let owner_id = Id::parse(f.contexts[0].authority.run_id().as_str()).unwrap();
    assert_eq!(
        f.broker.extension_display_counts().unwrap().get(&owner_id),
        Some(&1)
    );
    {
        let mut state = f.broker.state.lock().unwrap();
        let closed = state
            .model
            .set_script_policy(false, Now::new(0, 10000).unwrap())
            .unwrap();
        state.removed(closed);
    }
    assert_eq!(
        f.broker
            .send_owned_action(&f.contexts[0], script, &mut || panic!("disabled script")),
        ActionDelivery::Stale
    );
    assert!(f.broker.state.lock().unwrap().targets.is_empty());
    assert!(
        !f.broker
            .extension_display_counts()
            .unwrap()
            .contains_key(&owner_id)
    );
    f.finish().await;
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn idle_worker_does_not_poll_clock_or_retain_the_broker_after_last_owner_drops() {
    let clients = Clients::new();
    let clock = Arc::new(TestClock::new());
    let source = Source::new(Arc::new(sodashitsu_domain::SessionDocument::empty(0)));
    let broker = Broker::new(source, clients, clock.clone()).unwrap();
    tokio::time::sleep(Duration::from_millis(30)).await;
    let before = clock.reads.load(Ordering::SeqCst);
    tokio::time::sleep(Duration::from_millis(30)).await;
    assert_eq!(clock.reads.load(Ordering::SeqCst), before);
    let weak = Arc::downgrade(&broker);
    drop(broker);
    tokio::time::timeout(Duration::from_secs(1), async {
        while weak.upgrade().is_some() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn display_authority_uses_the_current_explicit_project_binding() {
    let fixture = Fixture::with_project(true).await;
    let result = fixture.set(0, "project-owned", "text", json!({}));
    fixture.finish().await;
    assert!(
        result.is_ok(),
        "current explicit project was replaced by a cwd-only binding"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn metadata_issuance_order_survives_updates_and_reclaims_closed_and_expired() {
    let f = Fixture::new().await;
    let first = f.set(0, "z", "text", json!({"dock":"left"})).unwrap();
    let second = f.set(1, "a", "text", json!({"ttlMs":1000})).unwrap();
    let names = || {
        f.broker
            .state
            .lock()
            .unwrap()
            .metadata(Now::new(f.clock.monotonic_ms(), f.clock.utc_ms()).unwrap())
            .unwrap()
            .into_iter()
            .map(|m| m.name().as_str().to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(names(), vec!["z", "a"]);
    assert_eq!(first["display"]["dock"], "left");
    assert!(f.set(1, "z", "text", json!({"dock":"right"})).is_err());
    let updated = f.set(0, "z", "text", json!({"dock":"right"})).unwrap();
    assert_eq!(target(&first).id(), target(&updated).id());
    assert_eq!(names(), vec!["z", "a"]);
    f.request(0, "display.close", json!({"paneId":f.pane,"name":"z"}))
        .unwrap();
    let recreated = f.set(0, "z", "text", json!({})).unwrap();
    assert_ne!(target(&first).id(), target(&recreated).id());
    assert_eq!(names(), vec!["a", "z"]);
    f.clock.mono.store(1001, Ordering::SeqCst);
    f.set(0, "last", "text", json!({})).unwrap();
    assert_eq!(names(), vec!["z", "last"]);
    assert_ne!(target(&second).id(), target(&recreated).id());
    assert_eq!(f.broker.state.lock().unwrap().issuance.len(), 2);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn extension_counts_follow_exact_run_and_ignore_pane_expired_closed_and_stopped() {
    let f = Fixture::new().await;
    let first_id = Id::parse(f.contexts[0].authority.run_id().as_str()).unwrap();
    let second_id = Id::parse(f.contexts[1].authority.run_id().as_str()).unwrap();
    f.set(0, "keep", "text", json!({})).unwrap();
    f.set(1, "expires", "text", json!({"ttlMs":1000})).unwrap();
    let pane_owner = Id::new().unwrap();
    {
        let mut state = f.broker.state.lock().unwrap();
        state
            .model
            .register_owner(Owner::pane(pane_owner, f.pane).unwrap())
            .unwrap();
        let params = json!({"paneId":f.pane,"name":"pane-owned","kind":"panel","format":"text","content":"not copied"});
        let Command::Set(input) = Command::from_value("display.set", Some(&params)).unwrap() else {
            panic!("set")
        };
        let metadata = state
            .model
            .set(pane_owner, input, Now::new(0, 10000).unwrap())
            .unwrap();
        state.installed(metadata.target());
    }
    let counts = f.broker.extension_display_counts().unwrap();
    assert_eq!(counts.get(&first_id), Some(&1));
    assert_eq!(counts.get(&second_id), Some(&1));
    assert!(!counts.contains_key(&pane_owner));
    f.clock.mono.store(1000, Ordering::SeqCst);
    let counts = f.broker.extension_display_counts().unwrap();
    assert_eq!(counts.get(&first_id), Some(&1));
    assert!(!counts.contains_key(&second_id));
    f.request(0, "display.close", json!({"paneId":f.pane,"name":"keep"}))
        .unwrap();
    assert!(
        !f.broker
            .extension_display_counts()
            .unwrap()
            .contains_key(&first_id)
    );
    f.set(0, "replacement", "text", json!({})).unwrap();
    f.broker.stopped(&f.contexts[0]);
    assert!(
        !f.broker
            .extension_display_counts()
            .unwrap()
            .contains_key(&first_id)
    );
    f.clients.stop();
    assert!(f.broker.extension_display_counts().is_none());
    f.finish().await;
}
