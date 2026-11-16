#![cfg(all(feature = "controller", target_os = "linux"))]
mod store_common;
use sodashitsu_extension_host::{
    controller::{
        Controller, Options,
        model::RunState,
        runtime::{Error, Executable, LaunchResolver},
    },
    launch::PrepareError,
};
use std::{
    fs,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use store_common::{Temp, directory, mode};
use tokio::time::timeout;
struct Native;
impl LaunchResolver for Native {
    fn select(
        &self,
        _: &sodashitsu_extension_host::controller::reconcile::Desired,
    ) -> Result<Executable, PrepareError> {
        Ok(Executable::Native {
            program: "/bin/sleep".into(),
            args: vec!["60".into()],
        })
    }
}
#[tokio::test]
async fn managed_start_reload_restart_rejects_resolver_without_verification() {
    use sodashitsu_extension_host::registration::{Entry, PackageRef, Scope};
    let h = Harness::new(Arc::new(Native));
    let entry = Entry::from_value(
        serde_json::json!({"id":"fixture","execution":{"kind":"native","program":"/fixture"}}),
        Scope::User,
    )
    .unwrap();
    let package = PackageRef::new(
        "12345678-1234-4234-8234-123456789abc",
        &"a".repeat(64),
        &entry.package_binding_digest().unwrap(),
    )
    .unwrap();
    let entry = entry.with_package(package).unwrap();
    let path = h.temp.0.join("state/extensions.json");
    fs::write(
        &path,
        serde_json::json!({"schema_version":1,"extensions":[entry]}).to_string(),
    )
    .unwrap();
    mode(path, 0o600);
    management_available(|| h.controller.start()).await;
    assert_eq!(h.controller.live_children(), 0);
    assert_eq!(h.controller.snapshot()[0].state, RunState::Backoff);
    management_available(|| h.controller.reload()).await;
    assert_eq!(h.controller.live_children(), 0);
    let result = timeout(Duration::from_secs(3), async {
        loop {
            match h.controller.restart("user:fixture").await {
                Err(Error::Busy) => tokio::task::yield_now().await,
                result => break result,
            }
        }
    })
    .await
    .unwrap();
    assert!(matches!(
        result,
        Err(Error::Prepare(PrepareError::PackageUnverified))
    ));
    assert_eq!(h.controller.live_children(), 0);
    assert!(h.controller.stop().await.complete);
    idle(&h.controller).await;
}
struct Harness {
    temp: Temp,
    controller: Controller,
}
impl Harness {
    fn new(resolver: Arc<dyn LaunchResolver>) -> Self {
        let temp = Temp::new();
        let state = temp.0.join("state");
        let session = temp.0.join("session");
        directory(&state);
        directory(&session);
        let mut options = Options::new(state, session, temp.0.clone());
        options.resolver = resolver;
        let controller = Controller::new(options).unwrap();
        Self { temp, controller }
    }
    fn config(&self, command: &str) {
        let p = self.temp.0.join("state/extensions.json");
        fs::write(
            &p,
            serde_json::json!({"schema_version":1,"extensions":[{"id":"fixture","main_view":{"title":command,"display":"fixture"},"execution":{"kind":"native","program":"/fixture"}}]}).to_string(),
        )
        .unwrap();
        mode(p, 0o600);
    }
}
async fn idle(c: &Controller) {
    timeout(Duration::from_secs(5), async {
        while c.live_children() != 0 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
}
#[tokio::test]
async fn explicit_native_start_repeat_restart_stop_and_restart_after_stop() {
    let h = Harness::new(Arc::new(Native));
    h.config("fixture-native");
    management_available(|| h.controller.start()).await;
    let first = h.controller.snapshot()[0].run_id.clone().unwrap();
    assert_eq!(h.controller.live_children(), 1);
    assert_eq!(h.controller.snapshot()[0].state, RunState::Running);
    management_available(|| h.controller.start()).await;
    assert_eq!(h.controller.snapshot()[0].run_id.as_ref(), Some(&first));
    management_available(|| h.controller.restart("user:fixture")).await;
    assert_ne!(h.controller.snapshot()[0].run_id.as_ref(), Some(&first));
    assert!(h.controller.stop().await.complete);
    idle(&h.controller).await;
    assert!(h.controller.snapshot()[0].run_id.is_none());
    management_available(|| h.controller.start()).await;
    assert!(h.controller.snapshot()[0].run_id.is_some());
    assert!(h.controller.stop().await.complete);
    idle(&h.controller).await;
}
struct Gated {
    entered: Mutex<Option<tokio::sync::oneshot::Sender<()>>>,
    leave: Mutex<std::sync::mpsc::Receiver<()>>,
    first: AtomicBool,
    marker: Option<PathBuf>,
}
impl LaunchResolver for Gated {
    fn select(
        &self,
        _: &sodashitsu_extension_host::controller::reconcile::Desired,
    ) -> Result<Executable, PrepareError> {
        if !self.first.swap(true, Ordering::AcqRel) {
            self.entered
                .lock()
                .unwrap()
                .take()
                .unwrap()
                .send(())
                .unwrap();
            self.leave
                .lock()
                .unwrap()
                .recv()
                .map_err(|_| PrepareError::AbsolutePathRequired)?;
        }
        Ok(if let Some(marker) = &self.marker {
            Executable::Native {
                program: "/usr/bin/touch".into(),
                args: vec![marker.as_os_str().to_owned()],
            }
        } else {
            Executable::Native {
                program: "/bin/sleep".into(),
                args: vec!["60".into()],
            }
        })
    }
}
#[tokio::test]
async fn stop_during_blocking_prepare_prevents_late_spawn_and_busy_is_bounded() {
    let (enter, entered) = tokio::sync::oneshot::channel();
    let (leave, wait) = std::sync::mpsc::channel();
    let h = Harness::new(Arc::new(Gated {
        entered: Mutex::new(Some(enter)),
        leave: Mutex::new(wait),
        first: AtomicBool::new(false),
        marker: None,
    }));
    h.config("fixture-native");
    let c = h.controller.clone();
    let start = tokio::spawn(async move { c.start().await });
    timeout(Duration::from_secs(3), entered)
        .await
        .unwrap()
        .unwrap();
    assert!(matches!(h.controller.start().await, Err(Error::Busy)));
    assert!(h.controller.stop().await.complete);
    let result = start.await.unwrap();
    leave.send(()).unwrap();
    assert!(matches!(result, Err(Error::Stale)));
    assert_eq!(h.controller.live_children(), 0);
    management_available(|| h.controller.start()).await;
    assert_eq!(h.controller.live_children(), 1);
    assert!(h.controller.stop().await.complete);
    idle(&h.controller).await;
}
#[tokio::test]
async fn config_change_during_prepare_is_checked_again_before_spawn() {
    let temp = Temp::new();
    let marker = temp.0.join("must-not-exist");
    let (enter, entered) = tokio::sync::oneshot::channel();
    let (leave, wait) = std::sync::mpsc::channel();
    let h = Harness::new(Arc::new(Gated {
        entered: Mutex::new(Some(enter)),
        leave: Mutex::new(wait),
        first: AtomicBool::new(false),
        marker: Some(marker.clone()),
    }));
    h.config("fixture-old");
    let c = h.controller.clone();
    let start = tokio::spawn(async move { c.start().await });
    timeout(Duration::from_secs(3), entered)
        .await
        .unwrap()
        .unwrap();
    h.config("fixture-new");
    leave.send(()).unwrap();
    start.await.unwrap().unwrap();
    assert_eq!(h.controller.live_children(), 0);
    assert!(!marker.exists());
    h.controller.stop().await;
}
#[tokio::test]
async fn last_user_handle_drop_stops_owned_process_even_with_monitor_alive() {
    let h = Harness::new(Arc::new(Native));
    h.config("fixture-native");
    management_available(|| h.controller.start()).await;
    let completion = h.controller.completion("user:fixture").unwrap();
    drop(h.controller);
    let r = timeout(Duration::from_secs(5), completion.wait())
        .await
        .unwrap();
    assert!(r.leader_reaped && r.io_drained && !r.timed_out && !r.group_signal_error);
}
#[tokio::test]
async fn registered_native_argv_normal_exit_and_reload() {
    let h = Harness::new(Arc::new(
        sodashitsu_extension_host::controller::runtime::Registered,
    ));
    fs::write(h.temp.0.join("state/extensions.json"), serde_json::json!({"schema_version":1,"extensions":[{"id":"fixture","execution":{"kind":"native","program":"/bin/sh","args":["-c","/bin/sleep 0.05; exit 0"]}}]}).to_string()).unwrap();
    mode(h.temp.0.join("state/extensions.json"), 0o600);
    management_available(|| h.controller.start()).await;
    let completion = h.controller.completion("user:fixture");
    if let Some(c) = completion {
        timeout(Duration::from_secs(5), c.wait()).await.unwrap();
    }
    idle(&h.controller).await;
    assert_eq!(h.controller.snapshot()[0].state, RunState::Exited);
    management_available(|| h.controller.start()).await;
    assert!(h.controller.snapshot()[0].run_id.is_none());
    management_available(|| h.controller.reload()).await;
    h.controller.stop().await;
}

fn capacity_harness(resolver: Arc<dyn LaunchResolver>) -> Harness {
    use sodashitsu_extension_host::{
        controller::model::{SessionSnapshot, Workspace},
        registration::{Document, Scope},
        trust::{Change, Document as TrustDocument, fingerprint},
    };
    let h = Harness::new(resolver);
    let entries = |n: usize| {
        serde_json::json!({"schema_version":1,"extensions":(0..n).map(|i|serde_json::json!({"id":format!("fixture{i}"),"execution":{"kind":"native","program":"/fixture"}})).collect::<Vec<_>>()}).to_string()
    };
    let user = h.temp.0.join("state/extensions.json");
    fs::write(&user, entries(16)).unwrap();
    mode(user, 0o600);
    let mut workspaces = Vec::new();
    let mut approvals = TrustDocument::default();
    for (index, n) in [16, 1].into_iter().enumerate() {
        let root = h.temp.0.join(format!("project{index}"));
        directory(root.join(".soda"));
        let body = entries(n);
        let config = root.join(".soda/extensions.json");
        fs::write(&config, &body).unwrap();
        mode(config, 0o600);
        for entry in Document::parse(body.as_bytes(), Scope::Project)
            .unwrap()
            .entries()
        {
            let root = root.to_str().unwrap();
            let digest = fingerprint(Some(root), entry).unwrap();
            approvals = approvals
                .plan(Change::Approve {
                    root,
                    entry,
                    expected: digest,
                    at_ms: 42,
                })
                .unwrap();
        }
        workspaces.push(Workspace {
            id: format!("00000000-0000-4000-8000-{:012}", index + 1),
            cwd: root.to_str().unwrap().into(),
            project_dir: Some(root.to_str().unwrap().into()),
        });
    }
    let approval = h.temp.0.join("session/extension-approvals.json");
    fs::write(&approval, approvals.to_json().unwrap()).unwrap();
    mode(approval, 0o600);
    h.controller
        .publish_snapshot(SessionSnapshot {
            workspaces,
            panes: vec![],
        })
        .unwrap();
    h
}
#[tokio::test]
async fn admission_counts_real_children_including_closing_at_32() {
    let h = capacity_harness(Arc::new(Native));
    management_available(|| h.controller.start()).await;
    let view = h.controller.snapshot();
    assert_eq!(view.len(), 33);
    assert_eq!(view.iter().filter(|v| v.run_id.is_some()).count(), 32);
    assert_eq!(
        view.iter()
            .filter(|v| v.state == RunState::OverLimit)
            .count(),
        1
    );
    assert_eq!(h.controller.live_children(), 32);
    // Reconcile before completions are observed cannot start the 33rd child.
    h.controller.stop_now();
    assert!(h.controller.live_children() <= 32);
    assert!(h.controller.stop().await.complete);
    idle(&h.controller).await;
}

struct EchoPorts {
    base: sodashitsu_extension_host::controller::ports::NoServices,
    calls: std::sync::atomic::AtomicUsize,
    stops: std::sync::atomic::AtomicUsize,
    integer_exact: AtomicBool,
}
impl EchoPorts {
    fn new() -> Self {
        Self {
            base: sodashitsu_extension_host::controller::ports::NoServices::new().unwrap(),
            calls: 0.into(),
            stops: 0.into(),
            integer_exact: false.into(),
        }
    }
}
impl sodashitsu_extension_host::controller::ports::Ports for EchoPorts {
    fn is_screen(&self, client: &str) -> bool {
        client == "screen"
    }
    fn features(
        &self,
        c: &sodashitsu_extension_host::controller::ports::RunContext,
    ) -> Result<
        sodashitsu_extension_host::controller::ports::Features,
        sodashitsu_extension_host::controller::ports::BusinessError,
    > {
        let mut f = self.base.features(c)?;
        f.methods.push("fixture.echo".into());
        Ok(f)
    }
    fn handle<'a>(
        &'a self,
        c: &'a sodashitsu_extension_host::controller::ports::RunContext,
        r: &'a sodashitsu_extension_host::request::Request,
    ) -> sodashitsu_extension_host::controller::ports::HandlerFuture<'a> {
        Box::pin(async move {
            use sodashitsu_extension_host::controller::ports::BusinessError;
            c.authority
                .with_run(|| self.calls.fetch_add(1, Ordering::AcqRel))
                .map_err(|_| BusinessError::internal())?;
            let value = r.params().and_then(|p| p.get("value"));
            if value.and_then(serde_json::Value::as_u64) == Some(9_007_199_254_740_993) {
                self.integer_exact.store(true, Ordering::Release);
            }
            Ok(value.cloned())
        })
    }
    fn stopped(&self, c: &sodashitsu_extension_host::controller::ports::RunContext) {
        assert!(!c.authority.is_current());
        self.stops.fetch_add(1, Ordering::AcqRel);
    }
}
struct Script {
    body: String,
    path: PathBuf,
}
impl LaunchResolver for Script {
    fn select(
        &self,
        _: &sodashitsu_extension_host::controller::reconcile::Desired,
    ) -> Result<Executable, PrepareError> {
        Ok(Executable::Native {
            program: "/bin/sh".into(),
            args: vec![
                "-c".into(),
                self.body.clone().into(),
                "controller-peer".into(),
                self.path.as_os_str().to_owned(),
            ],
        })
    }
}
#[tokio::test]
async fn controller_pump_native_values_notifications_errors_and_private_log() {
    let temp = Temp::new();
    let output = temp.0.join("reply.jsonl");
    let mut script = String::from(": > \"$1\"\nprintf 'private diagnostic\\n' >&2\n");
    let read = "IFS= read -r line || exit 90; printf '%s\\n' \"$line\" >> \"$1\"\n";
    script.push_str(read);
    script.push_str(read);
    for (request, reply) in [
        (
            r#"{"method":"fixture.echo","id":1,"params":{"value":9007199254740993}}"#,
            true,
        ),
        (r#"{"method":"not-supported","id":2}"#, true),
        ("!", true),
        (r#"{"method":"fixture.echo","params":{"value":4}}"#, false),
        (
            r#"{"method":"fixture.echo","id":3,"params":{"value":"native😀"}}"#,
            true,
        ),
    ] {
        script.push_str(&format!("printf '%s\\n' '{request}'\n"));
        if reply {
            script.push_str(read);
        }
    }
    let state = temp.0.join("state");
    let session = temp.0.join("session");
    directory(&state);
    directory(&session);
    let config = state.join("extensions.json");
    fs::write(
        &config,
        r#"{"schema_version":1,"extensions":[{"id":"fixture","execution":{"kind":"native","program":"/fixture"}}]}"#,
    )
    .unwrap();
    mode(config, 0o600);
    let ports = Arc::new(EchoPorts::new());
    let mut options = Options::new(state, session, temp.0.clone());
    options.resolver = Arc::new(Script {
        body: script,
        path: output.clone(),
    });
    let c = Controller::with_ports(options, ports.clone()).unwrap();
    management_available(|| c.start()).await;
    let completion = c.completion("user:fixture").unwrap();
    let report = timeout(Duration::from_secs(8), completion.wait())
        .await
        .unwrap();
    assert_eq!(report.code, Some(0));
    idle(&c).await;
    let text = fs::read_to_string(output).unwrap();
    let lines: Vec<_> = text.lines().collect();
    assert_eq!(lines.len(), 6, "{text}");
    let hello: serde_json::Value = serde_json::from_str(lines[0]).unwrap();
    assert_eq!(hello["type"], "ext.hello");
    assert_eq!(
        hello["methods"],
        serde_json::json!(["ext.features", "ext.panes", "fixture.echo"])
    );
    assert_eq!(hello["display"]["scriptEnabled"], false);
    assert_eq!(hello["display"]["limits"]["contentBytes"], 2097152);
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(lines[1]).unwrap(),
        serde_json::json!({"type":"ext.panes","panes":[]})
    );
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(lines[2]).unwrap(),
        serde_json::json!({"type":"ext.result","id":1,"ok":true,"result":9007199254740993u64})
    );
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(lines[3]).unwrap()["error"]["code"],
        "unsupported"
    );
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(lines[4]).unwrap()["type"],
        "ext.error"
    );
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(lines[5]).unwrap()["result"],
        "native😀"
    );
    assert_eq!(ports.calls.load(Ordering::Acquire), 3);
    assert!(ports.integer_exact.load(Ordering::Acquire));
    assert_eq!(ports.stops.load(Ordering::Acquire), 1);
    let log = c.log("user:fixture").unwrap();
    assert_eq!(log.lines, vec!["private diagnostic"]);
    assert_eq!(log.dropped, 0);
    assert!(c.stop().await.complete);
}

struct GatePorts {
    base: EchoPorts,
    release: AtomicBool,
    active: std::sync::atomic::AtomicUsize,
    max: std::sync::atomic::AtomicUsize,
    entered: tokio::sync::Notify,
    gate: tokio::sync::Notify,
}
impl GatePorts {
    fn new() -> Self {
        Self {
            base: EchoPorts::new(),
            release: false.into(),
            active: 0.into(),
            max: 0.into(),
            entered: tokio::sync::Notify::new(),
            gate: tokio::sync::Notify::new(),
        }
    }
}
struct Active<'a>(&'a std::sync::atomic::AtomicUsize);
impl Drop for Active<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}
impl sodashitsu_extension_host::controller::ports::Ports for GatePorts {
    fn features(
        &self,
        c: &sodashitsu_extension_host::controller::ports::RunContext,
    ) -> Result<
        sodashitsu_extension_host::controller::ports::Features,
        sodashitsu_extension_host::controller::ports::BusinessError,
    > {
        self.base.features(c)
    }
    fn handle<'a>(
        &'a self,
        c: &'a sodashitsu_extension_host::controller::ports::RunContext,
        r: &'a sodashitsu_extension_host::request::Request,
    ) -> sodashitsu_extension_host::controller::ports::HandlerFuture<'a> {
        Box::pin(async move {
            let n = self.active.fetch_add(1, Ordering::AcqRel) + 1;
            self.max.fetch_max(n, Ordering::AcqRel);
            let _active = Active(&self.active);
            self.entered.notify_one();
            let notified = self.gate.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if !self.release.load(Ordering::Acquire) {
                notified.await;
            }
            self.base.handle(c, r).await
        })
    }
    fn stopped(&self, c: &sodashitsu_extension_host::controller::ports::RunContext) {
        self.base.stopped(c);
    }
}
struct PerEntryScript {
    body: String,
    directory: PathBuf,
}
impl LaunchResolver for PerEntryScript {
    fn select(
        &self,
        d: &sodashitsu_extension_host::controller::reconcile::Desired,
    ) -> Result<Executable, PrepareError> {
        Ok(Executable::Native {
            program: "/bin/sh".into(),
            args: vec![
                "-c".into(),
                self.body.clone().into(),
                "controller-peer".into(),
                self.directory.join(d.entry.id()).into_os_string(),
            ],
        })
    }
}
fn waiting_peer() -> String {
    String::from(
        "IFS= read -r h || exit 91\nIFS= read -r p || exit 92\nprintf '%s\\n' '{\"method\":\"fixture.echo\",\"id\":1,\"params\":{\"value\":1}}'\nIFS= read -r result || exit 93\nprintf '%s\\n' \"$result\" > \"$1\"\n",
    )
}
#[tokio::test]
async fn controller_request_workers_are_two_and_third_packet_waits_without_loss() {
    let temp = Temp::new();
    let state = temp.0.join("state");
    let session = temp.0.join("session");
    directory(&state);
    directory(&session);
    let path = state.join("extensions.json");
    fs::write(&path,serde_json::json!({"schema_version":1,"extensions":[{"id":"a","execution":{"kind":"native","program":"/fixture"}},{"id":"b","execution":{"kind":"native","program":"/fixture"}},{"id":"c","execution":{"kind":"native","program":"/fixture"}}]}).to_string()).unwrap();
    mode(path, 0o600);
    let ports = Arc::new(GatePorts::new());
    let mut options = Options::new(state, session, temp.0.clone());
    options.resolver = Arc::new(PerEntryScript {
        body: waiting_peer(),
        directory: temp.0.clone(),
    });
    let c = Controller::with_ports(options, ports.clone()).unwrap();
    management_available(|| c.start()).await;
    let completions: Vec<_> = ["user:a", "user:b", "user:c"]
        .iter()
        .map(|key| c.completion(key).unwrap())
        .collect();
    timeout(Duration::from_secs(3), async {
        while ports.active.load(Ordering::Acquire) < 2 {
            ports.entered.notified().await;
        }
    })
    .await
    .unwrap();
    assert_eq!(ports.max.load(Ordering::Acquire), 2);
    assert_eq!(c.live_children(), 3);
    ports.release.store(true, Ordering::Release);
    ports.gate.notify_waiters();
    for completion in completions {
        let r = timeout(Duration::from_secs(8), completion.wait())
            .await
            .unwrap();
        assert_eq!(r.code, Some(0));
    }
    idle(&c).await;
    assert_eq!(ports.base.calls.load(Ordering::Acquire), 3);
    assert_eq!(ports.max.load(Ordering::Acquire), 2);
    assert_eq!(ports.active.load(Ordering::Acquire), 0);
    assert_eq!(ports.base.stops.load(Ordering::Acquire), 3);
    for name in ["a", "b", "c"] {
        let line = fs::read_to_string(temp.0.join(name)).unwrap();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(line.trim()).unwrap()["result"],
            1
        );
    }
    c.stop().await;
}
#[tokio::test]
async fn controller_handler_deadline_revokes_before_delayed_side_effect() {
    let temp = Temp::new();
    let state = temp.0.join("state");
    let session = temp.0.join("session");
    directory(&state);
    directory(&session);
    let path = state.join("extensions.json");
    fs::write(
        &path,
        r#"{"schema_version":1,"extensions":[{"id":"fixture","execution":{"kind":"native","program":"/fixture"}}]}"#,
    )
    .unwrap();
    mode(path, 0o600);
    let ports = Arc::new(GatePorts::new());
    let mut options = Options::new(state, session, temp.0.clone());
    options.resolver = Arc::new(Script {
        body: waiting_peer(),
        path: temp.0.join("must-not-exist"),
    });
    let c = Controller::with_ports(options, ports.clone()).unwrap();
    management_available(|| c.start()).await;
    let completion = c.completion("user:fixture").unwrap();
    timeout(Duration::from_secs(3), async {
        while ports.active.load(Ordering::Acquire) == 0 {
            ports.entered.notified().await;
        }
    })
    .await
    .unwrap();
    timeout(Duration::from_secs(8), completion.wait())
        .await
        .unwrap();
    idle(&c).await;
    ports.release.store(true, Ordering::Release);
    ports.gate.notify_waiters();
    assert_eq!(ports.base.calls.load(Ordering::Acquire), 0);
    assert_eq!(ports.active.load(Ordering::Acquire), 0);
    assert_eq!(ports.base.stops.load(Ordering::Acquire), 1);
    assert_eq!(
        c.snapshot()[0].last_exit.as_ref().unwrap().reason,
        sodashitsu_extension_host::controller::model::ExitReason::NotReading
    );
    assert!(!temp.0.join("must-not-exist").exists());
    c.stop().await;
}

struct EventPorts {
    base: EchoPorts,
    ready: Mutex<
        Option<
            tokio::sync::oneshot::Sender<sodashitsu_extension_host::controller::ports::RunContext>,
        >,
    >,
    closed: std::sync::atomic::AtomicUsize,
}
impl sodashitsu_extension_host::controller::ports::Ports for EventPorts {
    fn features(
        &self,
        c: &sodashitsu_extension_host::controller::ports::RunContext,
    ) -> Result<
        sodashitsu_extension_host::controller::ports::Features,
        sodashitsu_extension_host::controller::ports::BusinessError,
    > {
        let mut f = self.base.base.features(c)?;
        f.methods.push("fixture.ready".into());
        f.events
            .extend(["display.action".into(), "display.closed".into()]);
        Ok(f)
    }
    fn handle<'a>(
        &'a self,
        c: &'a sodashitsu_extension_host::controller::ports::RunContext,
        _: &'a sodashitsu_extension_host::request::Request,
    ) -> sodashitsu_extension_host::controller::ports::HandlerFuture<'a> {
        Box::pin(async move {
            if let Some(tx) = self.ready.lock().unwrap().take() {
                let _ = tx.send(c.clone());
            }
            Ok(None)
        })
    }
    fn close_owned(&self, _: &sodashitsu_extension_host::controller::ports::RunContext, _: &str) {
        self.closed.fetch_add(1, Ordering::AcqRel);
    }
    fn stopped(&self, c: &sodashitsu_extension_host::controller::ports::RunContext) {
        self.base.stopped(c);
    }
}
#[tokio::test]
async fn owned_callbacks_do_not_reenter_fence_and_out_of_scope_actions_are_dropped() {
    use sodashitsu_extension_host::controller::{
        model::{Pane, SessionSnapshot, Workspace},
        ports::OwnedEvent,
    };
    use sodashitsu_protocol::json::{self as native, Limits};
    const WS: &str = "00000000-0000-4000-8000-000000000001";
    const PANE: &str = "00000000-0000-4000-8000-000000000002";
    let temp = Temp::new();
    let output = temp.0.join("events.jsonl");
    let state = temp.0.join("state");
    let session = temp.0.join("session");
    directory(&state);
    directory(&session);
    let config = state.join("extensions.json");
    fs::write(
        &config,
        r#"{"schema_version":1,"extensions":[{"id":"fixture","execution":{"kind":"native","program":"/fixture"}}]}"#,
    )
    .unwrap();
    mode(config, 0o600);
    let (ready, entered) = tokio::sync::oneshot::channel();
    let ports = Arc::new(EventPorts {
        base: EchoPorts::new(),
        ready: Mutex::new(Some(ready)),
        closed: 0.into(),
    });
    let body = String::from(
        ": > \"$1\"\nIFS= read -r h || exit 91\nIFS= read -r p || exit 92\nprintf '%s\\n' '{\"method\":\"fixture.ready\"}'\nn=0\nwhile IFS= read -r line; do\n printf '%s\\n' \"$line\" >> \"$1\"\n case \"$line\" in *'\"type\":\"display.closed\"'*) n=$((n+1)); if [ \"$n\" -eq 2 ]; then exit 0; fi;; esac\ndone\nexit 93\n",
    );
    let mut options = Options::new(state, session, temp.0.clone());
    options.resolver = Arc::new(Script {
        body,
        path: output.clone(),
    });
    let c = Controller::with_ports(options, ports.clone()).unwrap();
    let wire = format!(
        r#"{{"id":"{PANE}","workspaceId":"{WS}","label":null,"workspaceLabel":"test","workspaceCwd":"/test","agent":null}}"#
    );
    c.publish_snapshot(SessionSnapshot {
        workspaces: vec![Workspace {
            id: WS.into(),
            cwd: temp.0.to_str().unwrap().into(),
            project_dir: None,
        }],
        panes: vec![Pane {
            id: PANE.into(),
            workspace_id: WS.into(),
            value: native::parse(wire.as_bytes(), Limits::default()).unwrap(),
        }],
    })
    .unwrap();
    management_available(|| c.start()).await;
    let completion = c.completion("user:fixture").unwrap();
    let context = timeout(Duration::from_secs(3), entered)
        .await
        .unwrap()
        .unwrap();
    let action = format!(
        r#"{{"type":"display.action","paneId":"{PANE}","name":"test","displayId":"22222222-2222-4222-8222-222222222222","version":"33333333-3333-4333-8333-333333333333","operationId":"44444444-4444-4444-8444-444444444444","action":"click","at":"2026-11-14T00:00:00.000Z"}}"#
    );
    let event =
        OwnedEvent::from_value(native::parse(action.as_bytes(), Limits::default()).unwrap())
            .unwrap();
    assert!(
        context
            .authority
            .with_pane(PANE, || c.owned_event(context.authority.run_id(), event))
            .unwrap(),
        "posting from a guarded domain callback must not lock the authority fence again"
    );
    c.publish_snapshot(SessionSnapshot::default()).unwrap();
    for reason in ["ttl", "pane_closed"] {
        let line = format!(
            r#"{{"type":"display.closed","paneId":"{PANE}","name":"test","displayId":"22222222-2222-4222-8222-222222222222","version":"33333333-3333-4333-8333-333333333333","reason":"{reason}","at":"2026-11-14T00:00:00.000Z"}}"#
        );
        assert!(
            c.owned_event(
                context.authority.run_id(),
                OwnedEvent::from_value(native::parse(line.as_bytes(), Limits::default()).unwrap())
                    .unwrap()
            )
        );
    }
    let report = timeout(Duration::from_secs(8), completion.wait())
        .await
        .unwrap();
    assert_eq!(report.code, Some(0));
    idle(&c).await;
    let lines = fs::read_to_string(output).unwrap();
    let events: Vec<serde_json::Value> = lines
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    assert!(!events.iter().any(|e| e["type"] == "display.action"));
    let closed: Vec<_> = events
        .iter()
        .filter(|e| e["type"] == "display.closed")
        .collect();
    assert_eq!(closed.len(), 2);
    assert_eq!(closed[0]["reason"], "out_of_scope");
    assert_eq!(closed[1]["reason"], "pane_closed");
    for (event, reason) in closed.iter().zip(["out_of_scope", "pane_closed"]) {
        assert_eq!(
            **event,
            serde_json::json!({"type":"display.closed","paneId":PANE,"name":"test","displayId":"22222222-2222-4222-8222-222222222222","version":"33333333-3333-4333-8333-333333333333","reason":reason,"at":"2026-11-14T00:00:00.000Z"})
        );
    }
    assert!(!lines.contains("private-event"));
    assert!(ports.closed.load(Ordering::Acquire) >= 1);
    assert_eq!(ports.base.stops.load(Ordering::Acquire), 1);
    c.stop().await;
}

#[tokio::test]
async fn bad_line_flood_stops_at_twenty_and_releases_child_slot_after_aborted_reader() {
    use sodashitsu_extension_host::controller::model::ExitReason;
    let temp = Temp::new();
    let state = temp.0.join("state");
    let session = temp.0.join("session");
    directory(&state);
    directory(&session);
    let config = state.join("extensions.json");
    fs::write(
        &config,
        r#"{"schema_version":1,"extensions":[{"id":"fixture","execution":{"kind":"native","program":"/fixture"}}]}"#,
    )
    .unwrap();
    mode(config, 0o600);
    let body = String::from(
        "i=0\nwhile [ \"$i\" -lt 1000 ]; do printf '!\\n'; i=$((i+1)); done\nwhile IFS= read -r line; do :; done\n",
    );
    let mut options = Options::new(state, session, temp.0.clone());
    options.resolver = Arc::new(Script {
        body,
        path: temp.0.join("unused"),
    });
    let c = Controller::new(options).unwrap();
    management_available(|| c.start()).await;
    let completion = c.completion("user:fixture").unwrap();
    let report = timeout(Duration::from_secs(8), completion.wait())
        .await
        .unwrap();
    assert!(report.leader_reaped && !report.timed_out && !report.group_signal_error);
    assert!(
        !report.io_drained,
        "the rate-paced trailing flood cannot reach EOF in the 200ms drain window"
    );
    idle(&c).await;
    assert_eq!(
        c.snapshot()[0].last_exit.as_ref().unwrap().reason,
        ExitReason::BadLines
    );
    assert_eq!(c.snapshot()[0].failures, 1);
    assert!(c.stop().await.complete);
}

struct LogicalClock(std::sync::atomic::AtomicU64);
impl sodashitsu_extension_host::controller::runtime::Clock for LogicalClock {
    fn monotonic_ms(&self) -> u64 {
        self.0.load(Ordering::Acquire)
    }
    fn utc_ms(&self) -> u64 {
        1_700_000_000_000 + self.monotonic_ms()
    }
}
fn action_harness() -> (Temp, Controller, Arc<LogicalClock>) {
    let temp = Temp::new();
    let state = temp.0.join("state");
    let session = temp.0.join("session");
    directory(&state);
    directory(&session);
    let clock = Arc::new(LogicalClock(0.into()));
    let mut options = Options::new(state, session, temp.0.clone());
    options.resolver = Arc::new(Native);
    options.clock = clock.clone();
    let controller = Controller::with_ports(options, Arc::new(EchoPorts::new())).unwrap();
    (temp, controller, clock)
}
fn write_action_config(path: &std::path::Path) {
    fs::write(
        path,
        r#"{"schema_version":1,"extensions":[{"id":"fixture","execution":{"kind":"native","program":"/fixture"}}]}"#,
    )
    .unwrap();
    mode(path, 0o600);
}
#[tokio::test]
async fn screen_actions_disable_enable_and_stale_registration_use_real_stores() {
    use sodashitsu_extension_host::controller::{
        actions::WriteProgress,
        model::{Decision, SessionSnapshot, Workspace},
    };
    let (temp, c, _) = action_harness();
    write_action_config(&temp.0.join("state/extensions.json"));
    let project = temp.0.join("project");
    directory(project.join(".soda"));
    write_action_config(&project.join(".soda/extensions.json"));
    c.publish_snapshot(SessionSnapshot {
        workspaces: vec![Workspace {
            id: "00000000-0000-4000-8000-000000000001".into(),
            cwd: project.to_str().unwrap().into(),
            project_dir: Some(project.to_str().unwrap().into()),
        }],
        panes: vec![],
    })
    .unwrap();
    management_available(|| c.start()).await;
    assert!(matches!(
        c.set_enabled(
            "agent",
            "user:fixture",
            c.registration("user:fixture").unwrap().digest,
            false
        ),
        Err(Error::ScreenRequired)
    ));
    let ticket = action_available(|| {
        c.set_enabled(
            "screen",
            "user:fixture",
            c.registration("user:fixture").unwrap().digest,
            false,
        )
    })
    .await
    .unwrap();
    assert!(matches!(
        ticket.wait().await,
        WriteProgress::Finished(Ok(_))
    ));
    settle_actions(&c).await;
    assert_eq!(
        c.snapshot()
            .iter()
            .find(|d| d.key == "user:fixture")
            .unwrap()
            .decision,
        Decision::Disabled
    );
    idle(&c).await;
    let p = c
        .snapshot()
        .into_iter()
        .find(|d| d.key != "user:fixture")
        .unwrap();
    assert_eq!(p.decision, Decision::Pending);
    let wrong = sodashitsu_extension_host::trust::Digest::from_hex(&"0".repeat(64)).unwrap();
    assert!(matches!(
        action_available(|| c.decide("screen", &p.key, wrong, true)).await,
        Err(Error::StaleRegistration)
    ));
    let approve = action_available(|| c.decide("screen", &p.key, p.digest, true))
        .await
        .unwrap();
    assert!(matches!(
        approve.wait().await,
        WriteProgress::Finished(Ok(_))
    ));
    settle_actions(&c).await;
    assert_eq!(
        c.snapshot().iter().find(|d| d.key == p.key).unwrap().state,
        RunState::Running
    );
    assert!(matches!(
        action_available(|| c.decide("screen", &p.key, p.digest, false)).await,
        Err(Error::StaleRegistration)
    ));
    let revoke = action_available(|| c.revoke("screen", project.to_str().unwrap(), "fixture"))
        .await
        .unwrap();
    assert!(matches!(
        revoke.wait().await,
        WriteProgress::Finished(Ok(_))
    ));
    settle_actions(&c).await;
    assert_eq!(
        c.snapshot()
            .iter()
            .find(|d| d.key == p.key)
            .unwrap()
            .decision,
        Decision::Pending
    );
    let deny = action_available(|| c.decide("screen", &p.key, p.digest, false))
        .await
        .unwrap();
    assert!(matches!(deny.wait().await, WriteProgress::Finished(Ok(_))));
    settle_actions(&c).await;
    assert_eq!(
        c.snapshot()
            .iter()
            .find(|d| d.key == p.key)
            .unwrap()
            .decision,
        Decision::Denied
    );
    let enable = action_available(|| {
        c.set_enabled(
            "screen",
            "user:fixture",
            c.registration("user:fixture").unwrap().digest,
            true,
        )
    })
    .await
    .unwrap();
    assert!(matches!(
        enable.wait().await,
        WriteProgress::Finished(Ok(_))
    ));
    settle_actions(&c).await;
    assert_eq!(
        c.snapshot()
            .iter()
            .find(|d| d.key == "user:fixture")
            .unwrap()
            .state,
        RunState::Running
    );
    assert!(c.stop().await.complete);
}
#[tokio::test]
async fn stopped_write_is_rejected_and_external_approval_loss_revokes_real_child() {
    use sodashitsu_extension_host::controller::{
        actions::WriteProgress,
        model::{SessionSnapshot, Workspace},
    };
    let (temp, c, clock) = action_harness();
    let project = temp.0.join("project");
    directory(project.join(".soda"));
    write_action_config(&project.join(".soda/extensions.json"));
    c.publish_snapshot(SessionSnapshot {
        workspaces: vec![Workspace {
            id: "00000000-0000-4000-8000-000000000001".into(),
            cwd: project.to_str().unwrap().into(),
            project_dir: Some(project.to_str().unwrap().into()),
        }],
        panes: vec![],
    })
    .unwrap();
    management_available(|| c.start()).await;
    let p = c.snapshot()[0].clone();
    let ticket = action_available(|| c.decide("screen", &p.key, p.digest, true))
        .await
        .unwrap();
    assert!(matches!(
        ticket.wait().await,
        WriteProgress::Finished(Ok(_))
    ));
    settle_actions(&c).await;
    let child = c.completion(&p.key).unwrap();
    let store = sodashitsu_extension_host::store::approval::ApprovalStore::new(
        temp.0.join("session"),
        sodashitsu_persist::operation::OperationPool::new(),
    );
    store_common::written(store.decide_denied(
        project.to_str().unwrap().into(),
        "fixture".into(),
        p.digest,
        0,
    ))
    .await
    .unwrap();
    clock.0.store(5001, Ordering::Release);
    settle_actions(&c).await;
    assert!(
        timeout(Duration::from_secs(3), child.wait())
            .await
            .unwrap()
            .leader_reaped
    );
    assert!(c.snapshot()[0].run_id.is_none());
    c.stop_now();
    assert!(matches!(
        action_available(|| c.revoke("screen", project.to_str().unwrap(), "fixture")).await,
        Err(Error::Stale)
    ));
    assert!(c.pending_write().is_none());
    let bytes = fs::read(temp.0.join("session/extension-approvals.json")).unwrap();
    let saved = sodashitsu_extension_host::trust::Document::parse(&bytes).unwrap();
    assert!(matches!(
        saved.lookup(project.to_str().unwrap(), "fixture", p.digest),
        sodashitsu_extension_host::trust::Lookup::Denied
    ));
}
#[tokio::test]
async fn logical_backoff_restarts_and_exhausts_after_five_crashes() {
    let temp = Temp::new();
    directory(temp.0.join("state"));
    directory(temp.0.join("session"));
    let config = temp.0.join("state/extensions.json");
    fs::write(
        &config,
        r#"{"schema_version":1,"extensions":[{"id":"fixture","execution":{"kind":"native","program":"/bin/sh","args":["-c","exit 7"]}}]}"#,
    )
    .unwrap();
    mode(config, 0o600);
    let clock = Arc::new(LogicalClock(0.into()));
    let mut opts = Options::new(temp.0.join("state"), temp.0.join("session"), temp.0.clone());
    opts.clock = clock.clone();
    let c = Controller::new(opts).unwrap();
    management_available(|| c.start()).await;
    let mut ids = Vec::new();
    for failure in 1..=5 {
        timeout(Duration::from_secs(5), async {
            loop {
                let view = c.snapshot();
                if view[0].failures == failure && view[0].run_id.is_none() {
                    break;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        let view = c.snapshot().remove(0);
        ids.push(view.last_exit.unwrap().run_id);
        if failure < 5 {
            assert_eq!(view.state, RunState::Backoff);
            clock.0.fetch_add(1000 << (failure - 1), Ordering::AcqRel);
            maintain_available(&c).await;
        } else {
            assert_eq!(view.state, RunState::Failed);
        }
    }
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), 5);
    clock.0.fetch_add(100_000, Ordering::AcqRel);
    maintain_available(&c).await;
    assert_eq!(c.snapshot()[0].state, RunState::Failed);
    assert!(c.stop().await.complete);
}

async fn settle_actions(c: &Controller) {
    timeout(Duration::from_secs(10), async {
        loop {
            match c.reload().await {
                Ok(()) => break,
                Err(Error::Busy) => tokio::task::yield_now().await,
                other => panic!("unexpected management result: {other:?}"),
            }
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn maintenance_prunes_only_approved_missing_roots_and_preserves_denials() {
    use sodashitsu_extension_host::{
        registration::{Entry, Scope},
        store::approval::ApprovalStore,
        trust::{Digest, fingerprint},
    };
    let (temp, c, _) = action_harness();
    let gone = temp.0.join("gone").to_str().unwrap().to_owned();
    let entry = Entry::from_value(
        serde_json::json!({"id":"fixture","execution":{"kind":"native","program":"/fixture"}}),
        Scope::Project,
    )
    .unwrap();
    let digest = fingerprint(Some(&gone), &entry).unwrap();
    let store = ApprovalStore::new(
        temp.0.join("session"),
        sodashitsu_persist::operation::OperationPool::new(),
    );
    store_common::written(store.decide_approved(gone.clone(), entry, digest, 42))
        .await
        .unwrap();
    store_common::written(store.decide_denied(
        gone,
        "other".into(),
        Digest::from_hex(&"0".repeat(64)).unwrap(),
        42,
    ))
    .await
    .unwrap();
    let path = temp.0.join("session/extension-approvals.json");
    management_available(|| c.start()).await;
    timeout(Duration::from_secs(5), async {
        loop {
            if let Some(ticket) = c.pending_write() {
                let _ = ticket.wait().await;
            }
            let read: serde_json::Value =
                serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
            if read["records"].as_array().unwrap().len() == 1 {
                assert_eq!(read["records"][0]["decision"]["state"], "denied");
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    assert!(c.stop().await.complete);
}

async fn maintain_available(c: &Controller) {
    timeout(Duration::from_secs(10), async {
        loop {
            match c.maintain_once().await {
                Ok(()) => break,
                Err(Error::Busy) => tokio::task::yield_now().await,
                other => panic!("unexpected maintenance result: {other:?}"),
            }
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn failed_forced_root_resolution_stays_required_across_normal_maintenance() {
    use sodashitsu_extension_host::controller::model::{SessionSnapshot, Workspace};
    use std::os::unix::fs::symlink;
    let (temp, c, _) = action_harness();
    let project = temp.0.join("project");
    directory(project.join(".soda"));
    let alias = temp.0.join("alias");
    symlink(&project, &alias).unwrap();
    let snapshot = || SessionSnapshot {
        workspaces: vec![Workspace {
            id: "00000000-0000-4000-8000-000000000001".into(),
            cwd: project.to_str().unwrap().into(),
            project_dir: Some(alias.to_str().unwrap().into()),
        }],
        panes: vec![],
    };
    c.publish_snapshot(snapshot()).unwrap();
    management_available(|| c.start()).await;
    assert!(c.snapshot().is_empty());
    write_action_config(&temp.0.join("state/extensions.json"));
    fs::remove_file(&alias).unwrap();
    symlink("alias", &alias).unwrap();
    settle_actions(&c).await; // explicit reload forces root revalidation and fails
    assert!(c.snapshot().is_empty());
    c.publish_snapshot(snapshot()).unwrap();
    maintain_available(&c).await; // normal retry must not turn the old binding into fresh proof
    let before_recovery = c.snapshot();
    fs::remove_file(&alias).unwrap();
    symlink(&project, &alias).unwrap();
    settle_actions(&c).await;
    let recovered = c.snapshot();
    assert!(c.stop().await.complete);
    assert!(before_recovery.is_empty());
    assert_eq!(recovered.len(), 1);
    assert_eq!(recovered[0].state, RunState::Running);
}

#[tokio::test(start_paused = true)]
async fn stopped_maintenance_has_no_periodic_clock_or_poll_activity() {
    struct CountClock(std::sync::atomic::AtomicUsize);
    impl sodashitsu_extension_host::controller::runtime::Clock for CountClock {
        fn monotonic_ms(&self) -> u64 {
            self.0.fetch_add(1, Ordering::AcqRel);
            0
        }
        fn utc_ms(&self) -> u64 {
            0
        }
    }
    let temp = Temp::new();
    directory(temp.0.join("state"));
    directory(temp.0.join("session"));
    let clock = Arc::new(CountClock(0.into()));
    let mut options = Options::new(temp.0.join("state"), temp.0.join("session"), temp.0.clone());
    options.clock = clock.clone();
    let c = Controller::new(options).unwrap();
    management_available(|| c.start()).await;
    c.stop_now();
    for _ in 0..20 {
        tokio::task::yield_now().await;
    }
    clock.0.store(0, Ordering::Release);
    tokio::time::advance(Duration::from_secs(60)).await;
    for _ in 0..20 {
        tokio::task::yield_now().await;
    }
    let calls = clock.0.load(Ordering::Acquire);
    drop(c);
    assert_eq!(
        calls, 0,
        "stopped drivers must wait for start/last-drop notification"
    );
}

#[tokio::test]
async fn normal_exit_reclaims_slot_for_over_limit_registration_without_restarting_exited_one() {
    struct ExitGate(Mutex<PathBuf>);
    impl LaunchResolver for ExitGate {
        fn select(
            &self,
            d: &sodashitsu_extension_host::controller::reconcile::Desired,
        ) -> Result<Executable, PrepareError> {
            if d.scope == sodashitsu_extension_host::registration::Scope::User
                && d.entry.id() == "fixture0"
            {
                Ok(Executable::Native {
                    program: "/bin/sh".into(),
                    args: vec![
                        "-c".into(),
                        r#"while [ ! -f "$1" ]; do sleep 0.01; done; exit 0"#.into(),
                        "fixture".into(),
                        self.0.lock().unwrap().as_os_str().into(),
                    ],
                })
            } else {
                Native.select(d)
            }
        }
    }
    let resolver = Arc::new(ExitGate(Mutex::new(PathBuf::new())));
    let h = capacity_harness(resolver.clone());
    let release = h.temp.0.join("release");
    *resolver.0.lock().unwrap() = release.clone();
    let c = &h.controller;
    management_available(|| c.start()).await;
    let waiting = c
        .snapshot()
        .into_iter()
        .find(|v| v.state == RunState::OverLimit)
        .unwrap()
        .key;
    // Establish the unchanged approval signature and consume initial dirty work
    // before triggering the exit. No reload/config/publish may create new work.
    timeout(Duration::from_secs(5), async {
        loop {
            if !c.resources().approval_poll_busy {
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    maintain_available(c).await;
    let completion = c.completion("user:fixture0").unwrap();
    fs::write(release, "exit").unwrap();
    assert_eq!(
        timeout(Duration::from_secs(5), completion.wait())
            .await
            .unwrap()
            .code,
        Some(0)
    );
    timeout(Duration::from_secs(5), async {
        loop {
            if c.snapshot()
                .iter()
                .any(|v| v.key == "user:fixture0" && v.state == RunState::Exited)
            {
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    maintain_available(c).await;
    let view = c.snapshot();
    let running = view.iter().filter(|v| v.run_id.is_some()).count();
    let waiting_started = view.iter().find(|v| v.key == waiting).unwrap().state;
    let exited = view
        .iter()
        .find(|v| v.key == "user:fixture0")
        .unwrap()
        .clone();
    assert!(c.stop().await.complete);
    assert_eq!(running, 32);
    assert_eq!(waiting_started, RunState::Running);
    assert_eq!(exited.state, RunState::Exited);
    assert!(exited.run_id.is_none());
    assert_eq!(exited.failures, 0);
}

async fn action_available<T>(mut operation: impl FnMut() -> Result<T, Error>) -> Result<T, Error> {
    timeout(Duration::from_secs(10), async {
        loop {
            match operation() {
                Err(Error::Busy) => tokio::task::yield_now().await,
                result => break result,
            }
        }
    })
    .await
    .unwrap()
}
async fn management_available<F, Fut>(mut operation: F)
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Result<(), Error>>,
{
    timeout(Duration::from_secs(10), async {
        loop {
            match operation().await {
                Ok(()) => break,
                Err(Error::Busy) => tokio::task::yield_now().await,
                other => panic!("unexpected management result: {other:?}"),
            }
        }
    })
    .await
    .unwrap()
}

#[tokio::test]
async fn current_metadata_digest_fence_and_completion_time_share_the_owned_write() {
    use sodashitsu_extension_host::{
        controller::{
            actions::WriteProgress,
            model::{Decision, SessionSnapshot},
        },
        registration::Scope,
        store::StoreError,
        trust::Digest,
    };
    let (temp, c, _) = action_harness();
    write_action_config(&temp.0.join("state/extensions.json"));
    c.publish_snapshot(SessionSnapshot::default()).unwrap();
    management_available(|| c.start()).await;
    let candidate = c.registration("user:fixture").unwrap();
    let initial = c
        .snapshot()
        .into_iter()
        .find(|v| v.key == candidate.key)
        .unwrap();
    assert_eq!(initial.id, "fixture");
    assert_eq!(initial.scope, Scope::User);
    assert!(initial.configured_enabled);
    assert!(!initial.disabled_by_user);
    assert!(!initial.group_writable);
    assert_eq!(initial.digest, candidate.digest);
    assert_eq!(initial.decision, candidate.decision);
    assert!(candidate.root.is_none());
    assert_eq!(candidate.entry.id(), "fixture");
    assert_eq!(
        candidate.entry.to_value()["execution"]["program"],
        "/fixture"
    );
    assert!(c.registration("not-registered").is_none());
    let wrong = Digest::from_hex(&"0".repeat(64)).unwrap();
    assert_ne!(wrong, candidate.digest);
    assert!(matches!(
        action_available(|| c.set_enabled("screen", &candidate.key, wrong, false)).await,
        Err(Error::StaleRegistration)
    ));
    assert!(!temp.0.join("state/extension-state.json").exists());
    let unchanged = c
        .snapshot()
        .into_iter()
        .find(|v| v.key == candidate.key)
        .unwrap();
    assert_eq!(unchanged.run_id, initial.run_id);
    assert_eq!(unchanged.decision, Decision::Eligible);
    let ticket =
        action_available(|| c.set_enabled("screen", &candidate.key, candidate.digest, false))
            .await
            .unwrap();
    let clone = ticket.clone();
    assert!(matches!(
        ticket.wait().await,
        WriteProgress::Finished(Ok(_))
    ));
    let completed = ticket
        .completed_at()
        .expect("final progress requires a completion time");
    assert!(completed <= std::time::Instant::now());
    assert_eq!(clone.completed_at(), Some(completed));
    settle_actions(&c).await;
    assert_eq!(ticket.completed_at(), Some(completed));
    let disabled = c
        .snapshot()
        .into_iter()
        .find(|v| v.key == candidate.key)
        .unwrap();
    assert!(disabled.configured_enabled);
    assert!(disabled.disabled_by_user);
    assert_eq!(disabled.decision, Decision::Disabled);
    // A terminal error also has a stable completion time; corrupt truth is not repaired.
    let file = temp.0.join("state/extension-state.json");
    fs::write(&file, b"invalid current state").unwrap();
    mode(&file, 0o600);
    let failed =
        action_available(|| c.set_enabled("screen", &candidate.key, candidate.digest, true))
            .await
            .unwrap();
    assert!(matches!(
        failed.wait().await,
        WriteProgress::Finished(Err(StoreError::StateInvalid))
    ));
    assert!(failed.completed_at().is_some());
    assert_eq!(ticket.completed_at(), Some(completed));
    assert_eq!(fs::read(&file).unwrap(), b"invalid current state");
    assert!(c.stop().await.complete);
}
