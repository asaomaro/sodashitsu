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
            program: "/bin/cat".into(),
            args: vec![],
        })
    }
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
            serde_json::json!({"extensions":[{"id":"fixture","command":command}]}).to_string(),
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
    h.controller.start().await.unwrap();
    let first = h.controller.snapshot()[0].run_id.clone().unwrap();
    assert_eq!(h.controller.live_children(), 1);
    assert_eq!(h.controller.snapshot()[0].state, RunState::Running);
    h.controller.start().await.unwrap();
    assert_eq!(h.controller.snapshot()[0].run_id.as_ref(), Some(&first));
    h.controller.restart("user:fixture").await.unwrap();
    assert_ne!(h.controller.snapshot()[0].run_id.as_ref(), Some(&first));
    assert!(h.controller.stop().await.complete);
    idle(&h.controller).await;
    assert!(h.controller.snapshot()[0].run_id.is_none());
    h.controller.start().await.unwrap();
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
                program: "/bin/cat".into(),
                args: vec![],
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
    h.controller.start().await.unwrap();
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
    h.controller.start().await.unwrap();
    let completion = h.controller.completion("user:fixture").unwrap();
    drop(h.controller);
    let r = timeout(Duration::from_secs(5), completion.wait())
        .await
        .unwrap();
    assert!(r.leader_reaped && r.io_drained && !r.timed_out && !r.group_signal_error);
}
#[tokio::test]
async fn real_legacy_command_normal_exit_and_reload() {
    let h = Harness::new(Arc::new(
        sodashitsu_extension_host::controller::runtime::Legacy,
    ));
    h.config("exit 0");
    h.controller.start().await.unwrap();
    let completion = h.controller.completion("user:fixture");
    if let Some(c) = completion {
        timeout(Duration::from_secs(5), c.wait()).await.unwrap();
    }
    idle(&h.controller).await;
    assert_eq!(h.controller.snapshot()[0].state, RunState::Exited);
    h.controller.start().await.unwrap();
    assert!(h.controller.snapshot()[0].run_id.is_none());
    h.controller.reload().await.unwrap();
    h.controller.stop().await;
}

#[tokio::test]
async fn admission_counts_real_children_including_closing_at_32() {
    use sodashitsu_extension_host::{
        approval::{Approved, Record, entry_digest, records_json},
        config::{PathFlavor, Scope, parse_extensions_json},
        controller::model::{SessionSnapshot, Workspace},
    };
    use sodashitsu_protocol::raw_json::Utf16String;
    let h = Harness::new(Arc::new(Native));
    let entries = |n: usize| {
        serde_json::json!({"extensions":(0..n).map(|i|serde_json::json!({"id":format!("fixture{i}"),"command":"fixture-native"})).collect::<Vec<_>>()}).to_string()
    };
    let user = h.temp.0.join("state/extensions.json");
    fs::write(&user, entries(16)).unwrap();
    mode(user, 0o600);
    let mut workspaces = Vec::new();
    let mut records = Vec::new();
    for (index, n) in [16, 1].into_iter().enumerate() {
        let root = h.temp.0.join(format!("project{index}"));
        directory(root.join(".soda"));
        let body = entries(n);
        let config = root.join(".soda/extensions.json");
        fs::write(&config, &body).unwrap();
        mode(config, 0o600);
        for entry in parse_extensions_json(&body, PathFlavor::Posix, Scope::Project).entries {
            let e = entry.entry();
            records.push(Record {
                root: root.to_str().unwrap().into(),
                id: e.id.clone(),
                approved: Some(Approved {
                    digest: entry_digest(root.to_str().unwrap(), e),
                    at: Utf16String::from("2026-11-14T00:00:00.000Z"),
                    entry: e.into(),
                }),
                denied: None,
            });
        }
        workspaces.push(Workspace {
            id: format!("00000000-0000-4000-8000-{:012}", index + 1),
            cwd: root.to_str().unwrap().into(),
            project_dir: Some(root.to_str().unwrap().into()),
        });
    }
    let approval = h.temp.0.join("session/extension-approvals.json");
    fs::write(&approval, records_json(&records)).unwrap();
    mode(approval, 0o600);
    h.controller
        .publish_snapshot(SessionSnapshot {
            workspaces,
            panes: vec![],
        })
        .unwrap();
    h.controller.start().await.unwrap();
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
