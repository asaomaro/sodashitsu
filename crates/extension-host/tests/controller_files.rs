#![cfg(all(feature = "controller", target_os = "linux"))]
mod store_common;
use sodashitsu_extension_host::{
    config::Scope,
    controller::{
        model::{Decision, Registry, SessionSnapshot, Workspace},
        reconcile::{CheckError, Files},
    },
};
use sodashitsu_persist::operation::{OperationPool, Outcome};
use sodashitsu_protocol::raw_json::Utf16String;
use std::{fs, sync::mpsc, time::Duration};
use store_common::{Temp, directory, mode, written};
const WS: &str = "00000000-0000-4000-8000-000000000001";
fn config(path: &std::path::Path, command: &str) {
    fs::write(
        path,
        serde_json::json!({"extensions":[{"id":"fixture","command":command}]}).to_string(),
    )
    .unwrap();
    mode(path, 0o600);
}
struct Harness {
    temp: Temp,
    registry: Registry,
    files: Files,
    root: std::path::PathBuf,
    epoch: u64,
}
impl Harness {
    fn new() -> Self {
        let temp = Temp::new();
        let state = temp.0.join("state");
        let session = temp.0.join("session");
        let root = temp.0.join("project");
        directory(&state);
        directory(&session);
        directory(root.join(".soda"));
        let registry = Registry::new();
        registry
            .publish(SessionSnapshot {
                workspaces: vec![Workspace {
                    id: WS.into(),
                    cwd: root.to_str().unwrap().into(),
                    project_dir: Some(root.to_str().unwrap().into()),
                }],
                panes: vec![],
            })
            .unwrap();
        let epoch = registry.begin().unwrap();
        let files = Files::new(registry.clone(), OperationPool::new(), state, session).unwrap();
        Self {
            temp,
            registry,
            files,
            root,
            epoch,
        }
    }
    fn user(&self) -> std::path::PathBuf {
        self.temp.0.join("state/extensions.json")
    }
    fn project(&self) -> std::path::PathBuf {
        self.root.join(".soda/extensions.json")
    }
}
#[tokio::test]
async fn real_user_and_project_config_approval_rechecks() {
    let h = Harness::new();
    config(&h.user(), "node user.mjs");
    config(&h.project(), "node project.mjs");
    let p = h.files.collect(h.epoch, false).await.unwrap();
    assert!(!p.transient);
    assert_eq!(p.desired.len(), 2);
    assert_eq!(p.desired[0].scope, Scope::User);
    assert_eq!(p.desired[0].decision, Decision::Eligible);
    assert_eq!(p.desired[1].decision, Decision::Pending);
    h.files.recheck(h.epoch, &p.desired[0]).await.unwrap();
    assert_eq!(
        h.files.recheck(h.epoch, &p.desired[1]).await.unwrap_err(),
        CheckError::Disabled
    );
    let project = &p.desired[1];
    written(h.files.approvals().decide_approved(
        project.root.clone().unwrap(),
        project.entry.clone(),
        project.digest,
        Utf16String::from("2026-11-14T00:00:00.000Z"),
    ))
    .await
    .unwrap();
    let p = h.files.collect(h.epoch, false).await.unwrap();
    assert_eq!(p.desired[1].decision, Decision::Eligible);
    h.files.recheck(h.epoch, &p.desired[1]).await.unwrap();
    written(
        h.files
            .approvals()
            .revoke(p.desired[1].root.clone().unwrap(), "fixture".into()),
    )
    .await
    .unwrap();
    assert_eq!(
        h.files.recheck(h.epoch, &p.desired[1]).await.unwrap_err(),
        CheckError::Approval
    );
    config(&h.user(), "node changed.mjs");
    assert_eq!(
        h.files.recheck(h.epoch, &p.desired[0]).await.unwrap_err(),
        CheckError::Changed
    );
}
#[tokio::test]
async fn disabled_and_corrupt_state_fail_closed_and_write_reservation_blocks_start() {
    let h = Harness::new();
    config(&h.user(), "node fixture.mjs");
    let p = h.files.collect(h.epoch, false).await.unwrap();
    let d = &p.desired[0];
    h.files.reserve_write().unwrap();
    assert_eq!(
        h.files.reserve_write().unwrap_err(),
        CheckError::WritePending
    );
    assert_eq!(
        h.files.recheck(h.epoch, d).await.unwrap_err(),
        CheckError::WritePending
    );
    h.files.release_write();
    written(h.files.state().set_disabled(
        Utf16String::from(d.key.as_str()),
        true,
        vec![Utf16String::from(d.key.as_str())],
    ))
    .await
    .unwrap();
    assert_eq!(
        h.files.recheck(h.epoch, d).await.unwrap_err(),
        CheckError::Disabled
    );
    fs::write(h.temp.0.join("state/extension-state.json"), "{").unwrap();
    let p = h.files.collect(h.epoch, false).await.unwrap();
    assert!(!p.transient);
    assert_eq!(p.desired[0].decision, Decision::Disabled);
    assert!(p.desired[0].disabled_by_user);
}
#[tokio::test]
async fn rejected_config_is_empty_and_unreadable_approval_is_pending() {
    let h = Harness::new();
    config(&h.user(), "node user.mjs");
    config(&h.project(), "node project.mjs");
    mode(h.user(), 0o666);
    let p = h.files.collect(h.epoch, false).await.unwrap();
    assert!(!p.transient);
    assert_eq!(p.desired.len(), 1);
    assert_eq!(p.desired[0].scope, Scope::Project);
    assert!(p.problems.iter().any(|p| p.scope == Some(Scope::User)));
    fs::write(h.files.approvals().file_path(), "{\"version\":2}").unwrap();
    mode(h.files.approvals().file_path(), 0o600);
    let p = h.files.collect(h.epoch, false).await.unwrap();
    assert_eq!(p.desired[0].decision, Decision::Pending);
    assert!(p.approvals.records.is_empty());
    assert!(p.approvals.problem.is_some());
}
#[tokio::test]
async fn busy_io_is_transient_but_approval_is_empty_and_no_none_root_is_cached() {
    let h = Harness::new();
    let pool = h.files.pool().clone();
    let mut operations = Vec::new();
    for _ in 0..2 {
        let (enter, entered) = mpsc::channel();
        let op = pool
            .start(Duration::from_secs(30), move |ctx| {
                enter.send(()).unwrap();
                ctx.wait(Duration::from_secs(30))
            })
            .unwrap();
        entered.recv().unwrap();
        operations.push(op);
    }
    let p = h.files.collect(h.epoch, false).await.unwrap();
    assert!(p.transient && p.saw_timeout);
    assert!(p.approvals.records.is_empty());
    assert!(h.registry.roots().is_empty());
    for op in operations {
        op.cancellation().cancel();
        match op.wait().await {
            Outcome::Cancelled(c) => {
                c.settled().await;
            }
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(pool.in_flight(), 0);
    let p = h.files.collect(h.epoch, false).await.unwrap();
    assert!(!p.transient);
    assert_eq!(h.registry.roots().len(), 1);
}
#[tokio::test]
async fn stopped_while_read_is_queued_returns_stale_and_does_not_publish_roots() {
    // A separate one-thread blocking runtime makes the read wait for admission to
    // a real worker. Stop wins before that worker is released, without a sleep.
    let h = Harness::new();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .max_blocking_threads(1)
        .build()
        .unwrap();
    let registry = h.registry.clone();
    let files = h.files.clone();
    let epoch = h.epoch;
    let thread = std::thread::spawn(move || {
        runtime.block_on(async move{
  let(enter,entered)=mpsc::channel();let(leave,wait)=mpsc::channel();let blocker=tokio::task::spawn_blocking(move||{enter.send(()).unwrap();wait.recv().unwrap();});entered.recv().unwrap();
  let collect=files.collect(epoch,true);tokio::pin!(collect);
  tokio::select!{biased;r=&mut collect=>panic!("unexpected completion {r:?}"),_=tokio::task::yield_now()=>{}}
  registry.stop();let result=collect.await;leave.send(()).unwrap();blocker.await.unwrap();assert_eq!(result.unwrap_err(),CheckError::Stale);
 })
    });
    thread.join().unwrap();
    assert!(h.registry.roots().is_empty());
}
#[tokio::test]
async fn folder_change_discards_stale_roots_and_force_refreshes_known_null() {
    let h = Harness::new();
    let p = h.files.collect(h.epoch, false).await.unwrap();
    assert!(!p.saw_timeout);
    assert_eq!(h.registry.roots()[WS].root.as_deref(), h.root.to_str());
    h.registry
        .publish(SessionSnapshot {
            workspaces: vec![Workspace {
                id: WS.into(),
                cwd: h.temp.0.to_str().unwrap().into(),
                project_dir: None,
            }],
            panes: vec![],
        })
        .unwrap();
    assert!(h.registry.roots().is_empty());
    h.files.collect(h.epoch, false).await.unwrap();
    assert_eq!(h.registry.roots()[WS].root, None);
    directory(h.temp.0.join(".git"));
    fs::write(h.temp.0.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
    h.files.collect(h.epoch, false).await.unwrap();
    assert_eq!(h.registry.roots()[WS].root, None);
    h.files.collect(h.epoch, true).await.unwrap();
    assert_eq!(h.registry.roots()[WS].root.as_deref(), h.temp.0.to_str());
}

#[tokio::test]
async fn transient_pass_preserves_user_but_revokes_project_and_prunes_only_missing_roots() {
    let h = Harness::new();
    config(&h.user(), "node user.mjs");
    config(&h.project(), "node project.mjs");
    let p = h.files.collect(h.epoch, false).await.unwrap();
    let d = &p.desired[1];
    written(h.files.approvals().decide_approved(
        d.root.clone().unwrap(),
        d.entry.clone(),
        d.digest,
        Utf16String::from("2026-11-14T00:00:00.000Z"),
    ))
    .await
    .unwrap();
    let p = h.files.collect(h.epoch, false).await.unwrap();
    assert_eq!(p.desired[1].decision, Decision::Eligible);
    assert!(
        h.files
            .prune_candidates(h.epoch, &p.approvals)
            .await
            .unwrap()
            .is_empty()
    );
    let mut pass = h.files.collect(h.epoch, false).await.unwrap();
    pass.transient = true;
    pass.approvals.records.clear();
    let effective = pass.effective_desired(&p.desired);
    assert_eq!(effective[0].decision, Decision::Eligible);
    assert_eq!(effective[1].decision, Decision::Pending);
    h.registry.publish(SessionSnapshot::default()).unwrap();
    assert!(
        h.files
            .prune_candidates(h.epoch, &p.approvals)
            .await
            .unwrap()
            .is_empty(),
        "closed workspace is not proof of deleted root"
    );
    fs::remove_dir_all(&h.root).unwrap();
    let candidates = h
        .files
        .prune_candidates(h.epoch, &p.approvals)
        .await
        .unwrap();
    assert_eq!(
        candidates,
        vec![(h.root.to_str().unwrap().into(), "fixture".into())]
    );
}

#[tokio::test]
async fn conservative_fail_closed_corrupt_state_overrides_transient() {
    let h = Harness::new();
    config(&h.user(), "node user.mjs");
    let old = h.files.collect(h.epoch, false).await.unwrap();
    fs::write(h.temp.0.join("state/extension-state.json"), "{").unwrap();
    mode(h.temp.0.join("state/extension-state.json"), 0o600);
    let mut failed = h.files.collect(h.epoch, false).await.unwrap();
    failed.transient = true; // An independent configuration read did not finish.
    let effective = failed.effective_desired(&old.desired);
    assert_eq!(
        effective[0].decision,
        Decision::Disabled,
        "definite corrupt disabled state overrides a transient config failure"
    );
    assert!(effective[0].disabled_by_user);
}

#[tokio::test]
async fn conservative_fail_closed_forced_root_failure_prevents_new_starts() {
    use std::os::unix::fs::symlink;
    let h = Harness::new();
    config(&h.user(), "node user.mjs");
    let alias = h.temp.0.join("project-alias");
    symlink(&h.root, &alias).unwrap();
    h.registry
        .publish(SessionSnapshot {
            workspaces: vec![Workspace {
                id: WS.into(),
                cwd: h.root.to_str().unwrap().into(),
                project_dir: Some(alias.to_str().unwrap().into()),
            }],
            panes: vec![],
        })
        .unwrap();
    h.files.collect(h.epoch, true).await.unwrap();
    fs::remove_file(&alias).unwrap();
    symlink("project-alias", &alias).unwrap();
    let failed = h.files.collect(h.epoch, true).await.unwrap();
    assert!(failed.saw_timeout);
    assert!(
        failed.transient,
        "failed forced resolution suppresses new starts even when the prior root binding is retained"
    );
    assert_eq!(h.registry.roots()[WS].root.as_deref(), h.root.to_str());
}
