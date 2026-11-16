use super::*;
use crate::{
    auth::{Command, Reply, Secret},
    runtime::{Config, Server, ServerHandle, auth_command, lifecycle::ClientLease, panes},
};
use serde_json::json;
use std::{os::unix::fs::PermissionsExt, path::PathBuf};
pub(in crate::runtime::displays) struct Fixture {
    pub(in crate::runtime::displays) path: PathBuf,
    pub(in crate::runtime::displays) server: ServerHandle,
    pub(in crate::runtime::displays) client: Option<ClientLease>,
    pub(in crate::runtime::displays) secret: Secret,
}
pub(in crate::runtime::displays) fn directory() -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "soda-prefs-{}",
        sodashitsu_domain::new_id().unwrap()
    ));
    std::fs::create_dir(&path).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
    path
}
fn config(path: &Path) -> Config {
    Config {
        state_dir: path.to_owned(),
        listen: "127.0.0.1:0".parse().unwrap(),
        tls: None,
    }
}
impl Fixture {
    pub(in crate::runtime::displays) async fn new(seed: Option<(&[u8], u32)>) -> Self {
        let path = directory();
        if let Some((bytes, mode)) = seed {
            std::fs::write(path.join(FILE), bytes).unwrap();
            std::fs::set_permissions(path.join(FILE), std::fs::Permissions::from_mode(mode))
                .unwrap();
        }
        Self::open(path).await
    }
    pub(in crate::runtime::displays) async fn open(path: PathBuf) -> Self {
        let mut server = Server::start(config(&path)).await.unwrap();
        let token = server.take_initial_token().unwrap();
        let secret = match auth_command(&server.shared.auth, Command::Login { token })
            .await
            .unwrap()
        {
            Reply::Login {
                session_id: Some(secret),
            } => secret,
            _ => panic!("login"),
        };
        let client = server
            .shared
            .clients
            .register(&server.shared.auth, secret.clone())
            .unwrap();
        Self {
            path,
            server,
            client: Some(client),
            secret,
        }
    }
    pub(in crate::runtime::displays) fn broker(&self) -> &Arc<Broker> {
        &self.server.shared.displays
    }
    pub(in crate::runtime::displays) fn grant(&self) -> ConnectionGrant {
        self.client
            .as_ref()
            .unwrap()
            .grant(&self.server.shared.auth)
            .unwrap()
    }
    pub(in crate::runtime::displays) fn document(&self) -> Document {
        self.broker().read_preferences(&self.grant()).unwrap()
    }
    fn submit(&self, value: bool) -> Ticket {
        self.broker()
            .change_preferences(
                self.grant(),
                Change {
                    version: self.document().version,
                    script_html_enabled: value,
                },
            )
            .unwrap()
    }
    fn pause(
        &self,
        phase: Phase,
    ) -> (
        tokio::sync::oneshot::Receiver<()>,
        std::sync::mpsc::Sender<()>,
    ) {
        let (entered, receive) = tokio::sync::oneshot::channel();
        let (release, wait) = std::sync::mpsc::channel();
        *self
            .broker()
            .preferences
            .get()
            .unwrap()
            .hooks
            .lock()
            .unwrap() = Some(Pause {
            phase,
            panic_after: false,
            entered,
            release: wait,
        });
        (receive, release)
    }
    async fn stop(mut self) -> PathBuf {
        drop(self.client.take());
        assert!(self.server.shutdown().await.unwrap().complete);
        self.path.clone()
    }
    pub(in crate::runtime::displays) async fn finish(self) {
        let path = self.stop().await;
        std::fs::remove_dir_all(path).unwrap();
    }
}
async fn finished(ticket: &mut Ticket) -> Report {
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            if let Progress::Finished(report) = ticket.current() {
                return report;
            }
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    })
    .await
    .unwrap()
}
#[test]
fn strict_document_rejects_duplicate_unknown_old_shape_invalid_uuid_and_non_boolean() {
    let id = Id::new().unwrap();
    assert!(
        Document::parse(
            json!({"schema_version":1,"version":id,"script_html_enabled":false})
                .to_string()
                .as_bytes()
        )
        .is_ok()
    );
    for value in [
        json!({"schema_version":2,"version":id,"script_html_enabled":false}),
        json!({"schema_version":1,"version":id,"script_html_enabled":false,"extra":0}),
        json!({"schema_version":1,"version":id,"scriptHtmlEnabled":false}),
        json!({"schema_version":1,"version":"00000000-0000-0000-0000-000000000000","script_html_enabled":false}),
        json!({"schema_version":1,"version":id,"script_html_enabled":0}),
    ] {
        assert!(Document::parse(value.to_string().as_bytes()).is_err());
    }
    assert!(Document::parse(format!("{{\"schema_version\":1,\"version\":\"{id}\",\"script_html_enabled\":false,\"script_html_enabled\":true}}").as_bytes()).is_err());
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn missing_read_and_noop_keep_one_memory_version_without_creating_a_file() {
    let f = Fixture::new(None).await;
    let first = f.document();
    assert!(!first.script_html_enabled);
    assert_eq!(f.document(), first);
    assert!(!f.path.join(FILE).exists());
    let report = finished(&mut f.submit(false)).await;
    assert_eq!(
        report,
        Report {
            document: first,
            changed: false,
            effect: TargetEffect::None,
            cleanup_incomplete: false,
            error: None
        }
    );
    assert!(!f.path.join(FILE).exists());
    assert_eq!(f.document(), first);
    f.finish().await;
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn current_saved_policy_and_version_survive_normal_restart_and_noop_preserves_bytes_and_mode()
{
    let f = Fixture::new(None).await;
    let first = f.document();
    let report = finished(&mut f.submit(true)).await;
    assert!(report.error.is_none());
    assert!(report.changed);
    assert_eq!(report.effect, TargetEffect::Replaced);
    assert_ne!(report.document.version, first.version);
    assert_eq!(f.document(), report.document);
    let bytes = std::fs::read(f.path.join(FILE)).unwrap();
    assert_eq!(Document::parse(&bytes).unwrap(), report.document);
    assert_eq!(
        std::fs::metadata(f.path.join(FILE))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
    let saved = report.document;
    let path = f.stop().await;
    let server = Server::start(config(&path)).await.unwrap();
    assert_eq!(
        server
            .shared
            .displays
            .state
            .lock()
            .unwrap()
            .preferences
            .as_ref()
            .unwrap()
            .document,
        saved
    );
    assert!(
        server
            .shared
            .displays
            .state
            .lock()
            .unwrap()
            .model
            .script_enabled()
    );
    assert!(server.shutdown().await.unwrap().complete);
    std::fs::remove_dir_all(path).unwrap();
    let pretty = format!(
        "{{\n \"script_html_enabled\": true, \"version\": \"{}\", \"schema_version\": 1\n}}\n",
        saved.version
    );
    let f = Fixture::new(Some((pretty.as_bytes(), 0o400))).await;
    let before = std::fs::metadata(f.path.join(FILE)).unwrap();
    let report = finished(&mut f.submit(true)).await;
    assert_eq!(report.effect, TargetEffect::None);
    assert!(!report.changed);
    assert_eq!(report.error, None);
    assert_eq!(std::fs::read(f.path.join(FILE)).unwrap(), pretty.as_bytes());
    let after = std::fs::metadata(f.path.join(FILE)).unwrap();
    use std::os::unix::fs::MetadataExt;
    assert_eq!(
        (before.ino(), before.mode(), before.mtime_nsec()),
        (after.ino(), after.mode(), after.mtime_nsec())
    );
    f.finish().await;
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn invalid_unsafe_and_unknown_preferences_refuse_startup_without_repair() {
    for variant in 0..7 {
        let path = directory();
        let target = path.join(FILE);
        let bytes = if variant == 0 {
            b"{bad".to_vec()
        } else if variant == 1 {
            json!({"schema_version":9,"version":Id::new().unwrap(),"script_html_enabled":false})
                .to_string()
                .into_bytes()
        } else if variant == 2 {
            vec![b' '; MAX_BYTES + 1]
        } else {
            json!({"schema_version":1,"version":Id::new().unwrap(),"script_html_enabled":false})
                .to_string()
                .into_bytes()
        };
        std::fs::write(&target, &bytes).unwrap();
        std::fs::set_permissions(
            &target,
            std::fs::Permissions::from_mode(if variant == 3 { 0o644 } else { 0o600 }),
        )
        .unwrap();
        if variant == 4 {
            let outside = path.join("target");
            std::fs::rename(&target, &outside).unwrap();
            std::os::unix::fs::symlink(&outside, &target).unwrap();
        }
        if variant == 5 {
            std::fs::hard_link(&target, path.join("second-link")).unwrap();
        }
        if variant == 6 {
            std::fs::remove_file(&target).unwrap();
            std::fs::create_dir(&target).unwrap();
        }
        assert!(
            Server::start(config(&path)).await.is_err(),
            "variant {variant}"
        );
        if variant != 6 {
            assert_eq!(std::fs::read(&target).unwrap(), bytes);
        }
        assert!(!path.join("auth.json").exists());
        assert!(!path.join("session.json").exists());
        std::fs::remove_dir_all(path).unwrap();
    }
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn external_disk_change_is_rejected_even_for_noop_and_stale_version_never_replays() {
    let f = Fixture::new(None).await;
    let original = f.document();
    let external =
        json!({"schema_version":1,"version":original.version,"script_html_enabled":false})
            .to_string();
    std::fs::write(f.path.join(FILE), external.as_bytes()).unwrap();
    std::fs::set_permissions(f.path.join(FILE), std::fs::Permissions::from_mode(0o600)).unwrap();
    let report = finished(&mut f.submit(false)).await;
    assert_eq!(report.error, Some(Error::Conflict));
    assert_eq!(report.effect, TargetEffect::None);
    assert_eq!(f.document(), original);
    assert_eq!(
        std::fs::read(f.path.join(FILE)).unwrap(),
        external.as_bytes()
    );
    let mut stale = f
        .broker()
        .change_preferences(
            f.grant(),
            Change {
                version: Id::new().unwrap(),
                script_html_enabled: true,
            },
        )
        .unwrap();
    let report = finished(&mut stale).await;
    assert_eq!(report.error, Some(Error::Conflict));
    assert_eq!(report.effect, TargetEffect::None);
    f.finish().await;
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_grant_and_source_are_rechecked_after_prepare_before_commit() {
    for revoke in [true, false] {
        let mut f = Fixture::new(None).await;
        let (entered, release) = f.pause(Phase::AfterPrepare);
        let mut ticket = f.submit(true);
        entered.await.unwrap();
        if revoke {
            drop(f.client.take());
        } else {
            f.server
                .shared
                .panes
                .call(
                    f.secret.clone(),
                    panes::Operation::Create {
                        cwd: f.path.to_str().unwrap().into(),
                        shell: "/bin/sh".into(),
                    },
                )
                .await
                .unwrap();
        }
        drop(release);
        let report = finished(&mut ticket).await;
        let missing = !f.path.join(FILE).exists();
        let disabled = !f.broker().state.lock().unwrap().model.script_enabled();
        let cleaned = !std::fs::read_dir(&f.path).unwrap().any(|e| {
            e.unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with(".soda-tmp-")
        });
        f.finish().await;
        assert_eq!(report.effect, TargetEffect::None);
        assert!(!report.changed);
        assert!(report.error.is_some());
        assert!(missing && disabled && cleaned);
    }
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn accepted_write_outlives_observer_abort_and_queue_is_bounded_without_resetting_intents() {
    let f = Fixture::new(None).await;
    let (entered, release) = f.pause(Phase::BeforeRead);
    let mut ticket = f.submit(true);
    entered.await.unwrap();
    let mut observing = ticket.clone();
    let observer = tokio::spawn(async move { observing.wait().await });
    observer.abort();
    let _ = observer.await;
    let mut queued = Vec::new();
    for _ in 0..8 {
        queued.push(f.submit(true));
    }
    assert!(matches!(
        f.broker().change_preferences(
            f.grant(),
            Change {
                version: f.document().version,
                script_html_enabled: true
            }
        ),
        Err(Error::Busy)
    ));
    drop(release);
    let report = finished(&mut ticket).await;
    assert_eq!(report.effect, TargetEffect::Replaced);
    assert_eq!(report.error, None);
    for ticket in &mut queued {
        let report = finished(ticket).await;
        assert_eq!(report.effect, TargetEffect::None);
        assert_eq!(report.error, Some(Error::Conflict));
    }
    assert!(f.document().script_html_enabled);
    f.finish().await;
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn deadline_during_actual_commit_reports_uncertain_then_preserves_late_effect_and_policy() {
    let f = Fixture::new(None).await;
    let (entered, release) = f.pause(Phase::InCommit);
    let mut ticket = f.submit(true);
    entered.await.unwrap();
    assert_eq!(
        tokio::time::timeout(Duration::from_secs(7), ticket.wait())
            .await
            .unwrap(),
        Progress::Uncertain
    );
    assert!(!f.document().script_html_enabled);
    assert_eq!(f.server.shared.files.pool.in_flight(), 1);
    drop(release);
    let report = finished(&mut ticket).await;
    assert_eq!(report.effect, TargetEffect::Replaced);
    assert_eq!(report.error, None);
    assert!(report.document.script_html_enabled);
    assert_eq!(f.document(), report.document);
    f.finish().await;
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_cleanup_failure_retains_applied_effect_and_does_not_claim_clean_shutdown() {
    let mut f = Fixture::new(None).await;
    let (entered, release) = f.pause(Phase::AfterPrepare);
    let mut ticket = f.submit(true);
    entered.await.unwrap();
    let temporary = std::fs::read_dir(&f.path)
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| {
            p.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with(".soda-tmp-")
        })
        .unwrap();
    std::fs::write(temporary.join("foreign-entry"), b"test-owned foreign entry").unwrap();
    drop(release);
    let report = finished(&mut ticket).await;
    assert_eq!(report.effect, TargetEffect::Replaced);
    assert!(report.changed);
    assert!(report.cleanup_incomplete);
    assert!(report.error.is_some());
    assert!(f.broker().state.lock().unwrap().model.script_enabled());
    assert!(
        !f.broker()
            .state
            .lock()
            .unwrap()
            .preferences
            .as_ref()
            .unwrap()
            .known
    );
    drop(f.client.take());
    assert!(f.server.shutdown().await.is_err());
    assert!(temporary.join("foreign-entry").exists());
    std::fs::remove_dir_all(f.path).unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn disk_target_is_rechecked_after_prepare_and_external_replacement_is_preserved() {
    let initial =
        json!({"schema_version":1,"version":Id::new().unwrap(),"script_html_enabled":false})
            .to_string();
    let f = Fixture::new(Some((initial.as_bytes(), 0o600))).await;
    let (entered, release) = f.pause(Phase::AfterPrepare);
    let mut ticket = f.submit(true);
    entered.await.unwrap();
    let external =
        json!({"schema_version":1,"version":Id::new().unwrap(),"script_html_enabled":false})
            .to_string();
    std::fs::write(f.path.join("incoming"), external.as_bytes()).unwrap();
    std::fs::set_permissions(
        f.path.join("incoming"),
        std::fs::Permissions::from_mode(0o600),
    )
    .unwrap();
    std::fs::rename(f.path.join("incoming"), f.path.join(FILE)).unwrap();
    drop(release);
    let report = finished(&mut ticket).await;
    assert_eq!(report.effect, TargetEffect::None);
    assert_eq!(report.error, Some(Error::Conflict));
    assert_eq!(
        std::fs::read(f.path.join(FILE)).unwrap(),
        external.as_bytes()
    );
    f.finish().await;
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn policy_off_reclaims_script_targets_frames_and_queues_in_the_same_model_publication() {
    use sodashitsu_extension_host::{controller::ports::ActionDelivery, request::parse_request};
    let path = directory();
    std::fs::write(path.join("extensions.json"),json!({"schema_version":1,"extensions":[{"id":"fixture","allow":["script-html"],"execution":{"kind":"native","program":"/bin/sleep","args":["60"]}}]}).to_string()).unwrap();
    std::fs::set_permissions(
        path.join("extensions.json"),
        std::fs::Permissions::from_mode(0o600),
    )
    .unwrap();
    let f = Fixture::open(path).await;
    assert!(finished(&mut f.submit(true)).await.error.is_none());
    let pane = f
        .server
        .shared
        .panes
        .call(
            f.secret.clone(),
            panes::Operation::Create {
                cwd: f.path.to_str().unwrap().into(),
                shell: "/bin/sh".into(),
            },
        )
        .await
        .unwrap()["pane_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let context = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if let Some(context) = f
                .broker()
                .state
                .lock()
                .unwrap()
                .contexts
                .values()
                .next()
                .cloned()
            {
                break context;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let call = |method: &str, params: serde_json::Value| {
        f.broker()
            .handle(
                &context,
                &parse_request(&json!({"id":1,"method":method,"params":params}).to_string())
                    .unwrap(),
            )
            .unwrap()
            .unwrap()
    };
    let metadata = call(
        "display.set",
        json!({"paneId":pane,"name":"status","kind":"panel","format":"script-html","content":"<p>private</p>"}),
    );
    let target=sodashitsu_display::Target::from_value(&json!({"pane_id":metadata["display"]["pane_id"],"id":metadata["display"]["id"],"version":metadata["display"]["version"]})).unwrap();
    let view = f.broker().attach_view(f.grant()).unwrap();
    let sub=view.subscribe(&json!({"pane_ids":[pane],"capabilities":{"panel":true,"band":true,"actions":true,"script_html":true,"collapse":true}})).unwrap();
    view.frame(&json!({"subscription":sub,"pane_id":pane,"id":target.id(),"version":target.version(),"state":"ready"})).unwrap();
    let drain = || {
        let token = view.next().unwrap().unwrap();
        let mut message = None;
        assert!(
            view.deliver(token, |raw| {
                message = Some(serde_json::from_str::<serde_json::Value>(raw).unwrap());
                Ok(())
            })
            .unwrap()
        );
        message.unwrap()
    };
    let meta = drain();
    view.acknowledge(&json!({"subscription":sub,"message_id":meta["message_id"]}))
        .unwrap();
    assert_eq!(
        call(
            "display.send",
            json!({"paneId":pane,"name":"status","data":"active"})
        )["queued"],
        1
    );
    let data = drain();
    assert_eq!(
        call(
            "display.send",
            json!({"paneId":pane,"name":"status","data":"queued"})
        )["queued"],
        1
    );
    let report = finished(&mut f.submit(false)).await;
    let reclaimed = {
        let state = f.broker().state.lock().unwrap();
        let sub = state.views.slots[&f.client.as_ref().unwrap().id()]
            .subscription
            .as_ref()
            .unwrap();
        (
            !state.model.script_enabled(),
            state.targets.is_empty(),
            sub.ready.is_empty(),
            sub.queued.is_empty(),
            sub.active.as_ref().is_some_and(|flight| flight.cancelled),
            sub.bytes > 0,
        )
    };
    let mut action_called = false;
    let delivery = context
        .authority
        .with_pane(&pane, || {
            f.broker().send_owned_action(&context, target, &mut || {
                action_called = true;
                ActionDelivery::Accepted
            })
        })
        .unwrap();
    let old_frame_rejected=view.frame(&json!({"subscription":sub,"pane_id":pane,"id":target.id(),"version":target.version(),"state":"ready"})).is_err();
    let acked = view
        .acknowledge(&json!({"subscription":sub,"message_id":data["message_id"]}))
        .unwrap();
    let remaining = f.broker().state.lock().unwrap().views.slots[&f.client.as_ref().unwrap().id()]
        .subscription
        .as_ref()
        .unwrap()
        .bytes;
    drop(view);
    f.finish().await;
    assert_eq!(report.error, None);
    assert!(!report.document.script_html_enabled);
    assert_eq!(reclaimed, (true, true, true, true, true, true));
    assert_eq!(delivery, ActionDelivery::Stale);
    assert!(!action_called);
    assert!(old_frame_rejected && acked);
    assert_eq!(remaining, 0);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn started_settings_io_keeps_the_real_server_lease_after_public_shutdown_wait_is_aborted() {
    let mut f = Fixture::new(None).await;
    let (entered, release) = f.pause(Phase::InCommit);
    let mut ticket = f.submit(true);
    entered.await.unwrap();
    drop(f.client.take());
    let path = f.path.clone();
    let stop = tokio::spawn(f.server.shutdown());
    tokio::time::sleep(Duration::from_millis(30)).await;
    assert!(!stop.is_finished());
    stop.abort();
    let _ = stop.await;
    assert!(matches!(
        Server::start(config(&path)).await,
        Err(Error::StateInUse)
    ));
    drop(release);
    assert_eq!(finished(&mut ticket).await.effect, TargetEffect::Replaced);
    let server = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            match Server::start(config(&path)).await {
                Ok(server) => break server,
                Err(Error::StateInUse) => tokio::time::sleep(Duration::from_millis(5)).await,
                Err(error) => panic!("unexpected restart {error:?}"),
            }
        }
    })
    .await
    .unwrap();
    assert!(
        server
            .shared
            .displays
            .state
            .lock()
            .unwrap()
            .model
            .script_enabled()
    );
    assert!(server.shutdown().await.unwrap().complete);
    std::fs::remove_dir_all(path).unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_blocking_worker_panic_is_terminal_and_faults_the_server_before_further_admission() {
    let mut f = Fixture::new(None).await;
    let (entered, release) = f.pause(Phase::BeforeRead);
    f.broker()
        .preferences
        .get()
        .unwrap()
        .hooks
        .lock()
        .unwrap()
        .as_mut()
        .unwrap()
        .panic_after = true;
    let grant = f.grant();
    let version = f.document().version;
    let mut ticket = f.submit(true);
    entered.await.unwrap();
    drop(release);
    let report = finished(&mut ticket).await;
    let status = f.server.shared.clients.status();
    let denied = f
        .broker()
        .change_preferences(
            grant,
            Change {
                version,
                script_html_enabled: true,
            },
        )
        .is_err();
    drop(f.client.take());
    let stop = f.server.shutdown().await;
    std::fs::remove_dir_all(f.path).unwrap();
    assert_eq!(report.effect, TargetEffect::None);
    assert_eq!(report.error, Some(Error::Persistence));
    assert_eq!(status, Status::Fault);
    assert!(denied);
    assert!(stop.is_err());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn deadline_before_blocking_worker_panic_still_faults_server_and_retains_the_outcome() {
    let mut f = Fixture::new(None).await;
    let (entered, release) = f.pause(Phase::BeforeRead);
    f.broker()
        .preferences
        .get()
        .unwrap()
        .hooks
        .lock()
        .unwrap()
        .as_mut()
        .unwrap()
        .panic_after = true;
    let mut ticket = f.submit(true);
    entered.await.unwrap();
    assert_eq!(
        tokio::time::timeout(Duration::from_secs(7), ticket.wait())
            .await
            .unwrap(),
        Progress::Uncertain
    );
    drop(release);
    let report = finished(&mut ticket).await;
    let status = f.server.shared.clients.status();
    drop(f.client.take());
    let stop = f.server.shutdown().await;
    std::fs::remove_dir_all(f.path).unwrap();
    assert_eq!(report.effect, TargetEffect::None);
    assert_eq!(report.error, Some(Error::Persistence));
    assert_eq!(status, Status::Fault);
    assert!(stop.is_err());
}
