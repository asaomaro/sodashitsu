use super::*;
use crate::{
    auth::{AuthService, Command, Options, Reply as AuthReply, Secret},
    runtime::{
        auth_command,
        caller::CallerGrant,
        finish_auth,
        lifecycle::{Clients, Status},
        panes::Source,
        storage::StateFiles,
    },
};
use sodashitsu_agent_observation::Request;
use sodashitsu_domain::{AppBinding, PaneContent, SessionDocument, Snapshot, Workspace, new_id};
use sodashitsu_extension_host::controller::{Controller, Options as ControllerOptions};
use sodashitsu_pty::{Geometry, Limits, Pty, SpawnSpec};
use std::{
    collections::BTreeMap,
    fs,
    os::unix::fs::DirBuilderExt,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};
use tokio::sync::Notify;

pub(in crate::runtime) struct Gate {
    entered: AtomicBool,
    wake: Notify,
    release: Mutex<Option<std::sync::mpsc::Receiver<()>>>,
    panic: AtomicBool,
}
pub(in crate::runtime) struct AdoptionGate {
    entered: Notify,
    release: tokio::sync::Semaphore,
}
impl AdoptionGate {
    pub(super) fn new() -> Arc<Self> {
        Arc::new(Self {
            entered: Notify::new(),
            release: tokio::sync::Semaphore::new(0),
        })
    }
    pub(super) async fn wait(&self) {
        self.entered.notify_one();
        self.release.acquire().await.unwrap().forget();
    }
    pub(in crate::runtime) async fn entered(&self) {
        tokio::time::timeout(Duration::from_secs(4), self.entered.notified())
            .await
            .unwrap();
    }
    pub(in crate::runtime) fn release(&self) {
        self.release.add_permits(1);
    }
}
impl Gate {
    pub(super) fn new() -> (Arc<Self>, std::sync::mpsc::Sender<()>) {
        let (send, receive) = std::sync::mpsc::channel();
        (
            Arc::new(Self {
                entered: AtomicBool::new(false),
                wake: Notify::new(),
                release: Mutex::new(Some(receive)),
                panic: AtomicBool::new(false),
            }),
            send,
        )
    }
    pub(super) fn enter(&self, _ctx: &sodashitsu_persist::operation::Context) {
        self.entered.store(true, Ordering::Release);
        self.wake.notify_one();
        self.release.lock().unwrap().take().unwrap().recv().unwrap();
        assert!(
            !self.panic.load(Ordering::Acquire),
            "private observation worker panic"
        );
    }
    pub(in crate::runtime) async fn entered(&self) {
        tokio::time::timeout(Duration::from_secs(4), async {
            while !self.entered.load(Ordering::Acquire) {
                self.wake.notified().await;
            }
        })
        .await
        .unwrap();
    }
}
struct Fixture {
    context: Arc<Context>,
    auth: AuthService,
    clients: Arc<Clients>,
    files: Arc<StateFiles>,
    source: Source,
    controller: Controller,
    session: Secret,
    token: Secret,
    workspace: uuid::Uuid,
    pane: uuid::Uuid,
    path: PathBuf,
}
impl Fixture {
    async fn new() -> Self {
        let path = std::env::temp_dir().join(format!("soda-agent-runtime-{}", new_id().unwrap()));
        fs::DirBuilder::new().mode(0o700).create(&path).unwrap();
        let clients = Clients::new();
        let (files, _) = StateFiles::open(path.join("state"), clients.clone())
            .await
            .unwrap();
        let auth = AuthService::start(files.clone(), Options::default(), clients.clone()).unwrap();
        auth_command(&auth, Command::Initialize).await.unwrap();
        let AuthReply::TokenIssue {
            token: Some(token), ..
        } = auth_command(&auth, Command::EnsureToken).await.unwrap()
        else {
            panic!("private token")
        };
        let AuthReply::Login {
            session_id: Some(session),
        } = auth_command(
            &auth,
            Command::Login {
                token: token.clone(),
            },
        )
        .await
        .unwrap()
        else {
            panic!("private session")
        };
        let w = Workspace::single(path.to_str().unwrap().into(), "/bin/sh".into()).unwrap();
        let workspace = w.id;
        let pane = w.tabs[0].panes[0].id;
        let mut snapshot = Snapshot::empty(1);
        snapshot.workspaces.push(w);
        let source = Source::new(Arc::new(SessionDocument::new(snapshot).unwrap()));
        let controller = Controller::new(ControllerOptions::new(
            path.clone(),
            path.clone(),
            path.clone(),
        ))
        .unwrap();
        source.bind_scope(controller.link()).unwrap();
        let context =
            Context::new(auth.clone(), clients.clone(), source.clone(), files.clone()).unwrap();
        Self {
            context,
            auth,
            clients,
            files,
            source,
            controller,
            session,
            token,
            workspace,
            pane,
            path,
        }
    }
    fn caller(&self) -> CallerGrant {
        self.context.caller(self.session.clone()).unwrap()
    }
    fn request(&self) -> Request {
        Request::new(self.workspace, self.pane, new_id().unwrap()).unwrap()
    }
    fn target(&self) -> Target {
        self.context.bind(self.caller(), self.request()).unwrap()
    }
    fn admission(&self) -> Admission {
        self.context.admit(self.target()).unwrap()
    }
    fn publish(&self, edit: impl FnOnce(&mut Snapshot)) {
        let before = self.source.current().unwrap();
        let mut snapshot = before.snapshot().clone();
        edit(&mut snapshot);
        self.source
            .publish_fixture(
                &before,
                Arc::new(SessionDocument::new(snapshot).unwrap()),
                &self.clients,
            )
            .unwrap();
    }
    fn cat(&self) -> Pty {
        Pty::spawn(
            SpawnSpec {
                program: "/bin/cat".into(),
                args: vec![],
                cwd: self.path.clone(),
                env: BTreeMap::from([
                    ("HOME".into(), self.path.clone().into_os_string()),
                    ("PATH".into(), "/usr/bin:/bin".into()),
                ]),
                geometry: Geometry::default(),
            },
            Limits {
                grace: Duration::from_millis(10),
                ..Limits::default()
            },
        )
        .unwrap()
    }
    async fn finish(self) {
        self.context.resources.shutdown().await.unwrap();
        self.controller.stop_now();
        finish_auth(&self.auth, &self.files).await.unwrap();
        let path = self.path.clone();
        drop(self);
        fs::remove_dir_all(path).unwrap();
    }
}
async fn stop(pty: &Pty) {
    pty.stop();
    let report = tokio::time::timeout(Duration::from_secs(4), pty.exit_observer().wait())
        .await
        .unwrap()
        .unwrap();
    assert!(report.leader_reaped && !report.timed_out);
}

#[tokio::test]
async fn actual_session_target_needs_no_websocket_or_project_fallback() {
    let f = Fixture::new().await;
    let target = f.target();
    assert_eq!(target.request().workspace_id(), f.workspace);
    target.check().unwrap();
    assert!(target.is_for(&f.context));
    assert!(matches!(
        f.context.caller(f.token.clone()),
        Err(Failure::Unauthorized)
    ));
    drop(target);
    f.finish().await;
}
#[tokio::test]
async fn native_runtime_pointer_and_target_auth_both_reject_foreign_valid_grants() {
    let a = Fixture::new().await;
    let b = Fixture::new().await;
    assert!(matches!(
        b.context.bind(a.caller(), b.request()),
        Err(Failure::Unauthorized)
    ));
    let mixed = CallerGrant::new(a.auth.clone(), b.clients.clone(), a.session.clone()).unwrap();
    assert!(matches!(
        b.context.bind(mixed, b.request()),
        Err(Failure::Unauthorized)
    ));
    let foreign_clients =
        CallerGrant::new(b.auth.clone(), a.clients.clone(), b.session.clone()).unwrap();
    assert!(matches!(
        b.context.bind(foreign_clients, b.request()),
        Err(Failure::Unauthorized)
    ));
    let target = a.target();
    assert!(matches!(
        b.context.admit(target),
        Err(Failure::Unauthorized)
    ));
    a.finish().await;
    b.finish().await;
}
#[tokio::test]
async fn actual_logout_and_rotation_invalidate_captured_targets() {
    let f = Fixture::new().await;
    let first = f.target();
    auth_command(
        &f.auth,
        Command::Logout {
            session_id: f.session.clone(),
        },
    )
    .await
    .unwrap();
    assert_eq!(first.check(), Err(Failure::Unauthorized));
    let AuthReply::Login {
        session_id: Some(session),
    } = auth_command(
        &f.auth,
        Command::Login {
            token: f.token.clone(),
        },
    )
    .await
    .unwrap()
    else {
        panic!("session")
    };
    let next = f
        .context
        .bind(f.context.caller(session).unwrap(), f.request())
        .unwrap();
    auth_command(&f.auth, Command::ResetToken).await.unwrap();
    assert_eq!(next.check(), Err(Failure::Unauthorized));
    drop(first);
    drop(next);
    f.finish().await;
}
#[tokio::test]
async fn source_membership_terminal_kind_and_literal_content_are_current() {
    let f = Fixture::new().await;
    assert!(matches!(
        f.context.bind(
            f.caller(),
            Request::new(new_id().unwrap(), f.pane, new_id().unwrap()).unwrap()
        ),
        Err(Failure::NotFound)
    ));
    assert!(matches!(
        f.context.bind(
            f.caller(),
            Request::new(f.workspace, new_id().unwrap(), new_id().unwrap()).unwrap()
        ),
        Err(Failure::NotFound)
    ));
    let target = f.target();
    f.publish(|s| {
        if let PaneContent::Terminal { shell, .. } = &mut s.workspaces[0].tabs[0].panes[0].content {
            *shell = "/bin/bash".into();
        }
    });
    assert_eq!(target.check(), Err(Failure::Changed));
    f.publish(|s| {
        s.workspaces[0].tabs[0].panes[0].content = PaneContent::App {
            binding: AppBinding {
                id: new_id().unwrap(),
                extension_key: "fixture.ext".into(),
            },
        }
    });
    assert!(matches!(
        f.context.bind(f.caller(), f.request()),
        Err(Failure::NotFound)
    ));
    drop(target);
    f.finish().await;
}
#[tokio::test]
async fn explicit_project_epoch_rejects_aba_but_labels_and_focus_do_not_invalidate() {
    let f = Fixture::new().await;
    let target = f.target();
    f.publish(|s| {
        s.workspaces[0].label = "renamed".into();
        s.workspaces[0].tabs[0].panes[0].label = Some("renamed pane".into());
    });
    target.check().unwrap();
    f.publish(|s| s.workspaces[0].project_dir = Some("/private-fixture-project".into()));
    f.publish(|s| s.workspaces[0].project_dir = None);
    assert_eq!(target.check(), Err(Failure::Changed));
    drop(target);
    f.finish().await;
}
#[tokio::test]
async fn deleted_workspace_then_same_ids_reinserted_does_not_revive_a_binding() {
    let f = Fixture::new().await;
    let target = f.target();
    let original = f.source.current().unwrap().snapshot().clone();
    f.publish(|s| s.workspaces.clear());
    assert_eq!(target.check(), Err(Failure::NotFound));
    f.publish(|s| *s = original);
    assert_eq!(target.check(), Err(Failure::Changed));
    drop(target);
    f.finish().await;
}
#[tokio::test]
async fn admission_has_two_slots_no_extra_queue_and_close_does_not_release_tickets() {
    let f = Fixture::new().await;
    let a = f.admission();
    let b = f.admission();
    assert!(matches!(f.context.admit(f.target()), Err(Failure::Busy)));
    assert_eq!(f.context.resources.admitted(), 2);
    drop(a);
    assert_eq!(f.context.resources.admitted(), 1);
    let c = f.admission();
    f.context.resources.stop();
    assert_eq!(b.target().check(), Err(Failure::Cancelled));
    assert_eq!(f.context.resources.admitted(), 2);
    assert!(matches!(
        f.context.caller(f.session.clone()),
        Err(Failure::Cancelled)
    ));
    drop(b);
    drop(c);
    assert_eq!(f.context.resources.admitted(), 0);
    f.finish().await;
}
#[tokio::test]
async fn admission_start_frequency_is_bounded_without_a_background_timer() {
    let f = Fixture::new().await;
    let began = Instant::now();
    for _ in 0..8 {
        drop(f.admission());
    }
    assert!(
        began.elapsed() < Duration::from_millis(800),
        "private fixture admission loop exceeded rate window"
    );
    assert!(matches!(f.context.admit(f.target()), Err(Failure::Busy)));
    assert_eq!(f.context.resources.in_flight(), 0);
    assert_eq!(f.context.resources.admitted(), 0);
    f.finish().await;
}
#[tokio::test]
async fn actual_worker_returns_an_owned_sample_and_keeps_admission_until_settlement() {
    let f = Fixture::new().await;
    let pty = f.cat();
    let admission = f.admission();
    let work = admission
        .start(pty.observation_probe(), Instant::now() + IO_TIMEOUT)
        .unwrap();
    let Read::Snapshot(sample, _) = work.wait().await.unwrap() else {
        panic!("actual owned sample")
    };
    assert_eq!(sample.processes()[0].pid(), pty.pid());
    assert_eq!(f.context.resources.in_flight(), 0);
    assert_eq!(f.context.resources.admitted(), 0);
    drop(sample);
    stop(&pty).await;
    drop(pty);
    f.finish().await;
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn held_observation_uses_the_same_physical_slots_without_renewing_login() {
    let f = Fixture::new().await;
    let caller = f.caller();
    let probe = f.cat();
    let deadline = Instant::now() + IO_TIMEOUT;
    let mut sample = probe.observation_probe().sample(deadline).unwrap();
    sample
        .pin_images(Instant::now() + Duration::from_secs(1))
        .unwrap();
    let image = sample.into_processes()[0].take_input_image().unwrap();
    let (first, release_first) = Gate::new();
    f.context.resources.gate(first.clone());
    let active_first = f
        .admission()
        .start(probe.observation_probe(), Instant::now() + IO_TIMEOUT)
        .unwrap();
    first.entered().await;

    let (second, release_second) = Gate::new();
    f.context.resources.gate(second.clone());
    let active_second = f
        .admission()
        .start(probe.observation_probe(), Instant::now() + IO_TIMEOUT)
        .unwrap();
    second.entered().await;
    assert_eq!(f.context.resources.in_flight(), 2);
    let last_seen = f.auth.session_last_seen_for_test(&f.session).unwrap();
    tokio::time::sleep(Duration::from_millis(3)).await;
    let held = f.context.bind_held(caller, f.request()).unwrap();
    assert!(matches!(f.context.admit(held.clone()), Err(Failure::Busy)));
    assert!(
        f.context
            .confirm_image(image.clone(), Instant::now() + Duration::from_millis(25))
            .await
            .is_none()
    );
    assert_eq!(f.context.resources.in_flight(), 2);
    assert_eq!(
        f.auth.session_last_seen_for_test(&f.session),
        Some(last_seen)
    );
    let context = f.context.clone();
    let waiting_image = image.clone();
    let waiting = tokio::spawn(async move {
        context
            .confirm_image(waiting_image, Instant::now() + IO_TIMEOUT)
            .await
    });
    tokio::time::sleep(Duration::from_millis(40)).await;
    let kept_waiting = !waiting.is_finished();
    assert_eq!(f.context.resources.in_flight(), 2);
    release_first.send(()).unwrap();
    release_second.send(()).unwrap();
    assert!(
        kept_waiting,
        "temporary observation pressure ended a valid check"
    );
    active_first.wait().await.unwrap();
    active_second.wait().await.unwrap();
    assert!(waiting.await.unwrap().is_some());
    // The two normal workers are allowed to renew the login as they finish.
    let last_seen = f.auth.session_last_seen_for_test(&f.session).unwrap();
    let expiry = last_seen + crate::auth::SESSION_TTL_MS;
    tokio::time::sleep(Duration::from_millis(3)).await;
    let admitted = f.context.admit(held.clone()).unwrap();
    let read = admitted
        .start(probe.observation_probe(), Instant::now() + IO_TIMEOUT)
        .unwrap();
    assert!(matches!(read.wait().await.unwrap(), Read::Snapshot(_, _)));
    assert!(
        f.context
            .confirm_image(image, Instant::now() + IO_TIMEOUT)
            .await
            .is_some()
    );
    held.check().unwrap();
    let current = f.auth.session_last_seen_for_test(&f.session).unwrap();
    assert_eq!(current, last_seen);
    assert_eq!(current + crate::auth::SESSION_TTL_MS, expiry);
    stop(&probe).await;
    drop(probe);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn slow_positive_image_check_does_not_reach_the_pty() {
    use sodashitsu_pty::{INPUT_PROOF_FRESHNESS, InputGate, InputWrite};
    let f = Fixture::new().await;
    let mut pty = f.cat();
    let deadline = Instant::now() + IO_TIMEOUT;
    let mut sampled = pty.observation_probe().sample(deadline).unwrap();
    sampled.pin_images(deadline).unwrap();
    let image = sampled.into_processes()[0].take_input_image().unwrap();
    assert!(image.executable_matches());
    let (gate, release) = Gate::new();
    *f.context.resources.confirm_before_lookup.lock().unwrap() = Some(gate.clone());
    let current = Arc::new(InputGate::default());
    let context = f.context.clone();
    assert!(current.prepare_with(move || {
        let context = context.clone();
        let image = image.clone();
        async move { context.confirm_image(image, deadline).await }
    }));
    let pending = pty
        .try_write_split_tracked_when(
            b"no bytes",
            b"\r",
            Duration::from_millis(20),
            deadline,
            current,
            |step| step.perform(),
        )
        .unwrap();
    gate.entered().await;
    tokio::time::sleep(INPUT_PROOF_FRESHNESS + Duration::from_millis(20)).await;
    release.send(()).unwrap();
    assert_eq!(pending.wait().await, InputWrite::Unwritten);
    assert!(
        tokio::time::timeout(Duration::from_millis(80), pty.read())
            .await
            .is_err()
    );
    stop(&pty).await;
    drop(pty);
    f.finish().await;
}

#[tokio::test]
async fn cancelled_observer_keeps_the_real_io_slot_and_ticket_until_actual_release() {
    let f = Fixture::new().await;
    let pty = f.cat();
    let (gate, release) = Gate::new();
    f.context.resources.gate(gate.clone());
    let admission = f.admission();
    let work = admission
        .start(pty.observation_probe(), Instant::now() + IO_TIMEOUT)
        .unwrap();
    let cancel = work.cancellation();
    gate.entered().await;
    drop(work);
    cancel.cancel();
    assert_eq!(f.context.resources.in_flight(), 1);
    assert_eq!(f.context.resources.admitted(), 1);
    release.send(()).unwrap();
    cancel.settled().await;
    tokio::time::timeout(Duration::from_secs(2), async {
        while f.context.resources.admitted() != 0 {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(f.context.resources.in_flight(), 0);
    stop(&pty).await;
    drop(pty);
    f.finish().await;
}
#[tokio::test]
async fn cancelled_waiter_and_shutdown_waiter_do_not_detach_actual_io() {
    let f = Fixture::new().await;
    let pty = f.cat();
    let (gate, release) = Gate::new();
    f.context.resources.gate(gate.clone());
    let admission = f.admission();
    let work = admission
        .start(pty.observation_probe(), Instant::now() + IO_TIMEOUT)
        .unwrap();
    let cancel = work.cancellation();
    gate.entered().await;
    let waiter = tokio::spawn(work.wait());
    waiter.abort();
    let _ = waiter.await;
    let resources = f.context.resources.clone();
    let closing = tokio::spawn(async move { resources.shutdown().await });
    tokio::time::sleep(Duration::from_millis(15)).await;
    assert!(!closing.is_finished());
    closing.abort();
    let _ = closing.await;
    assert_eq!(f.context.resources.in_flight(), 1);
    assert_eq!(f.context.resources.admitted(), 1);
    release.send(()).unwrap();
    cancel.settled().await;
    f.context.resources.shutdown().await.unwrap();
    stop(&pty).await;
    drop(pty);
    f.finish().await;
}
#[tokio::test]
async fn physical_deadline_does_not_publish_early_completion_or_free_a_slot() {
    let f = Fixture::new().await;
    let pty = f.cat();
    let (gate, release) = Gate::new();
    f.context.resources.gate(gate.clone());
    let admission = f.admission();
    let work = admission
        .start(
            pty.observation_probe(),
            Instant::now() + Duration::from_millis(30),
        )
        .unwrap();
    gate.entered().await;
    let waiting = tokio::spawn(work.wait());
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(!waiting.is_finished());
    assert_eq!(f.context.resources.in_flight(), 1);
    assert_eq!(f.context.resources.admitted(), 1);
    release.send(()).unwrap();
    assert!(matches!(waiting.await.unwrap(), Ok(Read::Stale)));
    assert_eq!(f.context.resources.in_flight(), 0);
    stop(&pty).await;
    drop(pty);
    f.finish().await;
}
#[tokio::test]
async fn private_worker_panic_faults_runtime_after_real_settlement_without_raw_exception() {
    let f = Fixture::new().await;
    let pty = f.cat();
    let (gate, release) = Gate::new();
    gate.panic.store(true, Ordering::Release);
    f.context.resources.gate(gate.clone());
    let admission = f.admission();
    let work = admission
        .start(pty.observation_probe(), Instant::now() + IO_TIMEOUT)
        .unwrap();
    gate.entered().await;
    release.send(()).unwrap();
    assert!(matches!(work.wait().await, Err(Failure::Internal)));
    assert_eq!(f.clients.status(), Status::Fault);
    assert_eq!(f.context.resources.in_flight(), 0);
    assert_eq!(f.context.resources.admitted(), 0);
    stop(&pty).await;
    drop(pty);
    f.finish().await;
}
#[tokio::test]
async fn binding_revoked_while_worker_is_accepted_never_returns_a_sample() {
    let f = Fixture::new().await;
    let pty = f.cat();
    let (gate, release) = Gate::new();
    f.context.resources.gate(gate.clone());
    let admission = f.admission();
    let work = admission
        .start(pty.observation_probe(), Instant::now() + IO_TIMEOUT)
        .unwrap();
    gate.entered().await;
    auth_command(
        &f.auth,
        Command::Logout {
            session_id: f.session.clone(),
        },
    )
    .await
    .unwrap();
    release.send(()).unwrap();
    assert!(matches!(work.wait().await, Err(Failure::Unauthorized)));
    assert_eq!(
        f.context.resources.reads(),
        0,
        "revoked caller reached actual probe IO"
    );
    assert_eq!(f.context.resources.in_flight(), 0);
    stop(&pty).await;
    drop(pty);
    f.finish().await;
}

#[tokio::test]
async fn accepted_physical_worker_is_the_last_namespace_lease_after_all_observers_drop() {
    let f = Fixture::new().await;
    let pty = f.cat();
    let (gate, release) = Gate::new();
    f.context.resources.gate(gate.clone());
    let admission = f.admission();
    let work = admission
        .start(pty.observation_probe(), Instant::now() + IO_TIMEOUT)
        .unwrap();
    let cancel = work.cancellation();
    gate.entered().await;
    drop(work);
    cancel.cancel();
    let weak = Arc::downgrade(&f.files);
    let path = f.path.clone();
    f.controller.stop_now();
    finish_auth(&f.auth, &f.files).await.unwrap();
    drop(f);
    assert!(
        weak.upgrade().is_some(),
        "actual worker lost namespace ownership"
    );
    assert!(
        StateFiles::open(path.join("state"), Clients::new())
            .await
            .is_err(),
        "accepted worker released namespace early"
    );
    release.send(()).unwrap();
    cancel.settled().await;
    tokio::time::timeout(Duration::from_secs(2), async {
        while weak.upgrade().is_some() {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    })
    .await
    .unwrap();
    let (next, _) = StateFiles::open(path.join("state"), Clients::new())
        .await
        .unwrap();
    drop(next);
    stop(&pty).await;
    drop(pty);
    fs::remove_dir_all(path).unwrap();
}

#[tokio::test]
async fn source_incomplete_publication_is_not_a_current_observation_target() {
    let f = Fixture::new().await;
    let target = f.target();
    let guard = f.source.block_publication_for_test();
    assert_eq!(target.check(), Err(Failure::Changed));
    drop(guard);
    target.check().unwrap();
    drop(target);
    f.finish().await;
}

#[tokio::test]
async fn project_epoch_changed_while_actual_worker_is_accepted_rejects_its_result() {
    let f = Fixture::new().await;
    let pty = f.cat();
    let (gate, release) = Gate::new();
    f.context.resources.gate(gate.clone());
    let admission = f.admission();
    let work = admission
        .start(pty.observation_probe(), Instant::now() + IO_TIMEOUT)
        .unwrap();
    gate.entered().await;
    f.publish(|s| s.workspaces[0].project_dir = Some("/private-new-project".into()));
    release.send(()).unwrap();
    assert!(matches!(work.wait().await, Err(Failure::Changed)));
    assert_eq!(f.context.resources.in_flight(), 0);
    stop(&pty).await;
    drop(pty);
    f.finish().await;
}

#[tokio::test]
async fn explicit_cancellation_waits_for_actual_worker_settlement() {
    let f = Fixture::new().await;
    let pty = f.cat();
    let (gate, release) = Gate::new();
    f.context.resources.gate(gate.clone());
    let work = f
        .admission()
        .start(pty.observation_probe(), Instant::now() + IO_TIMEOUT)
        .unwrap();
    let cancel = work.cancellation();
    gate.entered().await;
    let waiting = tokio::spawn(work.wait());
    cancel.cancel();
    tokio::time::sleep(Duration::from_millis(15)).await;
    assert!(!waiting.is_finished());
    assert_eq!(f.context.resources.in_flight(), 1);
    assert_eq!(f.context.resources.admitted(), 1);
    release.send(()).unwrap();
    assert!(matches!(waiting.await.unwrap(), Err(Failure::Cancelled)));
    assert_eq!(f.context.resources.in_flight(), 0);
    stop(&pty).await;
    drop(pty);
    f.finish().await;
}

#[tokio::test]
async fn worker_panic_after_observer_drop_still_faults_the_actual_runtime() {
    let f = Fixture::new().await;
    let pty = f.cat();
    let (gate, release) = Gate::new();
    gate.panic.store(true, Ordering::Release);
    f.context.resources.gate(gate.clone());
    let work = f
        .admission()
        .start(pty.observation_probe(), Instant::now() + IO_TIMEOUT)
        .unwrap();
    let cancel = work.cancellation();
    gate.entered().await;
    drop(work);
    cancel.cancel();
    release.send(()).unwrap();
    cancel.settled().await;
    assert_eq!(f.clients.status(), Status::Fault);
    assert_eq!(f.context.resources.in_flight(), 0);
    assert_eq!(f.context.resources.admitted(), 0);
    stop(&pty).await;
    drop(pty);
    f.finish().await;
}

#[tokio::test]
async fn actual_probe_result_is_discarded_after_caller_revocation() {
    let f = Fixture::new().await;
    let pty = f.cat();
    let (gate, release) = Gate::new();
    f.context.resources.after_sample_gate(gate.clone());
    let work = f
        .admission()
        .start(pty.observation_probe(), Instant::now() + IO_TIMEOUT)
        .unwrap();
    gate.entered().await;
    assert_eq!(f.context.resources.reads(), 1);
    auth_command(
        &f.auth,
        Command::Logout {
            session_id: f.session.clone(),
        },
    )
    .await
    .unwrap();
    release.send(()).unwrap();
    assert!(matches!(work.wait().await, Err(Failure::Unauthorized)));
    assert_eq!(f.context.resources.in_flight(), 0);
    stop(&pty).await;
    drop(pty);
    f.finish().await;
}

#[tokio::test]
async fn actual_probe_result_is_discarded_after_project_epoch_changes() {
    let f = Fixture::new().await;
    let pty = f.cat();
    let (gate, release) = Gate::new();
    f.context.resources.after_sample_gate(gate.clone());
    let work = f
        .admission()
        .start(pty.observation_probe(), Instant::now() + IO_TIMEOUT)
        .unwrap();
    gate.entered().await;
    assert_eq!(f.context.resources.reads(), 1);
    f.publish(|s| s.workspaces[0].project_dir = Some("/private-after-probe".into()));
    release.send(()).unwrap();
    assert!(matches!(work.wait().await, Err(Failure::Changed)));
    assert_eq!(f.context.resources.in_flight(), 0);
    stop(&pty).await;
    drop(pty);
    f.finish().await;
}

mod http_tests;
mod owner_tests;
