#![cfg(all(feature = "controller", target_os = "linux", target_env = "gnu"))]
mod store_common;
use serde_json::{Value, json};
use sodashitsu_extension_host::controller::{
    Controller, Error, Options,
    ports::{BusinessError, Features, HandlerFuture, NoServices, Ports, RunContext},
};
use std::{
    fs,
    future::Future,
    sync::{Arc, Mutex},
    time::Duration,
};
use store_common::{Temp, directory, mode};

struct Capture {
    base: NoServices,
    contexts: Mutex<Vec<RunContext>>,
}
impl Ports for Capture {
    fn features(&self, c: &RunContext) -> Result<Features, BusinessError> {
        let mut contexts = self.contexts.lock().unwrap();
        if !contexts
            .iter()
            .any(|old| old.authority.run_id() == c.authority.run_id())
        {
            contexts.push(c.clone());
        }
        self.base.features(c)
    }
    fn handle<'a>(
        &'a self,
        c: &'a RunContext,
        r: &'a sodashitsu_extension_host::request::Request,
    ) -> HandlerFuture<'a> {
        self.base.handle(c, r)
    }
}
fn entry(title: &str) -> Value {
    json!({"id":"fixture","execution":{"kind":"native","program":"/bin/sleep","args":["60"]},"main_view":{"title":title,"display":"main","mobile_display":"mobile","terminal_display":"terminal","requires_project":true},"views":(0..16).map(|n|json!({"id":format!("view_{n}"),"title":format!("{title} {n}"),"placements":["right","band-top"],"targets":["tab","pane"],"requires_project":true,"assistant":true,"terminal":"markdown"})).collect::<Vec<_>>()})
}
fn config(temp: &Temp, entries: Vec<Value>) {
    let path = temp.0.join("state/extensions.json");
    fs::write(
        &path,
        json!({"schema_version":1,"extensions":entries}).to_string(),
    )
    .unwrap();
    mode(path, 0o600);
}
fn setup() -> (Temp, Controller, Arc<Capture>) {
    let temp = Temp::new();
    let state = temp.0.join("state");
    let session = temp.0.join("session");
    directory(&state);
    directory(&session);
    let capture = Arc::new(Capture {
        base: NoServices::new().unwrap(),
        contexts: Mutex::new(vec![]),
    });
    let controller = Controller::with_ports(
        Options::new(state, session, temp.0.clone()),
        capture.clone(),
    )
    .unwrap();
    (temp, controller, capture)
}
async fn manage<F, Fut>(mut op: F)
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<(), Error>>,
{
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            match op().await {
                Err(Error::Busy) => tokio::task::yield_now().await,
                result => break result.unwrap(),
            }
        }
    })
    .await
    .unwrap();
}
async fn context(capture: &Capture, count: usize) -> RunContext {
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            if let Some(c) = capture.contexts.lock().unwrap().get(count - 1).cloned() {
                return c;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap()
}
#[tokio::test]
async fn actual_admission_freezes_key_digest_and_all_declarations_until_new_run() {
    let (temp, c, capture) = setup();
    config(&temp, vec![entry("private original title")]);
    manage(|| c.start()).await;
    let first = context(&capture, 1).await;
    let original = c.registration("user:fixture").unwrap();
    let declarations = first.app_declarations();
    let first_check = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        assert!(first.authority.is_current());
        assert_eq!(declarations.key(), original.key);
        assert_eq!(declarations.digest(), original.digest);
        assert_eq!(declarations.main_view(), original.entry.main_view());
        assert_eq!(declarations.views(), original.entry.views());
        assert_eq!(declarations.views().len(), 16);
        assert_eq!(
            declarations.main_view().unwrap().mobile_display.as_deref(),
            Some("mobile")
        );
        assert!(declarations.views()[0].requires_project);
        let features = capture.base.features(&first).unwrap();
        assert!(
            !features
                .methods
                .iter()
                .chain(&features.events)
                .any(|name| name.starts_with("app."))
        );
        assert_eq!(features.events.len(), 5);
        assert!(!format!("{:?}", declarations).contains("private original title"));
    }));
    config(&temp, vec![entry("private replacement title")]);
    manage(|| c.reload()).await;
    let replacement = context(&capture, 2).await;
    let replacement_check = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        assert_ne!(first.authority.run_id(), replacement.authority.run_id());
        assert!(!first.authority.is_current());
        assert!(replacement.authority.is_current());
        assert_eq!(
            first.app_declarations().main_view().unwrap().title,
            "private original title"
        );
        assert_eq!(
            replacement.app_declarations().main_view().unwrap().title,
            "private replacement title"
        );
        assert_ne!(
            declarations.digest(),
            replacement.app_declarations().digest()
        );
    }));
    assert!(c.stop().await.complete);
    assert_eq!(c.live_children(), 0);
    // Reap our exact processes before propagating a negative-control assertion.
    for check in [first_check, replacement_check] {
        if let Err(panic) = check {
            std::panic::resume_unwind(panic);
        }
    }
}
#[tokio::test]
async fn disabled_registration_never_becomes_an_admitted_declaration() {
    let (temp, c, capture) = setup();
    let mut disabled = entry("private disabled title");
    disabled["enabled"] = json!(false);
    config(&temp, vec![disabled]);
    manage(|| c.start()).await;
    let children = c.live_children();
    let empty = capture.contexts.lock().unwrap().is_empty();
    let unstarted = c.snapshot()[0].run_id.is_none();
    assert!(c.stop().await.complete);
    assert_eq!(children, 0);
    assert!(empty);
    assert!(unstarted);
}

#[tokio::test]
async fn unapproved_project_candidates_never_leak_into_admitted_declarations() {
    use sodashitsu_extension_host::controller::model::{Decision, SessionSnapshot, Workspace};
    let (temp, c, capture) = setup();
    let root = temp.0.join("project");
    directory(root.join(".soda"));
    let path = root.join(".soda/extensions.json");
    fs::write(
        &path,
        json!({"schema_version":1,"extensions":[entry("private unapproved candidate")]})
            .to_string(),
    )
    .unwrap();
    mode(path, 0o600);
    c.publish_snapshot(SessionSnapshot {
        workspaces: vec![Workspace {
            id: "11111111-1111-4111-8111-111111111111".into(),
            cwd: root.to_str().unwrap().into(),
            project_dir: Some(root.to_str().unwrap().into()),
        }],
        panes: vec![],
    })
    .unwrap();
    manage(|| c.start()).await;
    let views = c.snapshot();
    let children = c.live_children();
    let empty = capture.contexts.lock().unwrap().is_empty();
    assert!(c.stop().await.complete);
    assert_eq!(views.len(), 1);
    assert_eq!(views[0].decision, Decision::Pending);
    assert!(views[0].run_id.is_none());
    assert_eq!(children, 0);
    assert!(empty);
}
