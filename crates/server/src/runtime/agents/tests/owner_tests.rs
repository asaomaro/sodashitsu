use super::*;
use crate::runtime::{
    lifecycle::ClientLease,
    panes::{BindingRun, GraphSettingsRequest, Hub, Operation, PinnedActor, PromptActor},
};
use sodashitsu_agent_observation::{Reply, Status as AgentStatus};
use uuid::Uuid;

struct Live {
    f: Fixture,
    hub: Arc<Hub>,
    run: Uuid,
    client: ClientLease,
}
impl Live {
    async fn new(known: bool) -> Self {
        Self::mode(known, false).await
    }
    async fn mode(known: bool, drawable: bool) -> Self {
        let f = Fixture::new().await;
        let program = if known {
            let program = f.path.join(if drawable { "codex" } else { "claude" });
            fs::copy("/bin/cat", &program).unwrap();
            program
        } else {
            PathBuf::from("/bin/cat")
        };
        let program = if drawable {
            use std::os::unix::fs::PermissionsExt;
            let launch = f.path.join("fixture-screen-launch");
            fs::write(
                &launch,
                format!(
                    "#!/bin/sh\n/usr/bin/stty -echo -icanon\nexec '{}'\n",
                    program.display()
                ),
            )
            .unwrap();
            fs::set_permissions(&launch, fs::Permissions::from_mode(0o700)).unwrap();
            launch
        } else {
            program
        };
        Self::launch(f, program).await
    }
    async fn launch(mut f: Fixture, program: PathBuf) -> Self {
        f.publish(|snapshot| {
            snapshot.workspaces[0].tabs[0].panes[0].content = PaneContent::Terminal {
                cwd: f.path.to_str().unwrap().into(),
                shell: program.to_str().unwrap().into(),
            }
        });
        // Seed this private namespace with the same native document before any Hub mutation.
        use std::os::unix::fs::PermissionsExt;
        let state = f.path.join("state/session.json");
        fs::write(&state, f.source.current().unwrap().to_json().unwrap()).unwrap();
        fs::set_permissions(&state, fs::Permissions::from_mode(0o600)).unwrap();
        let hub = Arc::new(
            Hub::start(
                f.source.current().unwrap(),
                f.files.clone(),
                f.auth.clone(),
                f.clients.clone(),
                None,
                0,
            )
            .unwrap(),
        );
        f.context = hub.agent_context();
        f.source = hub.source();
        f.source.bind_scope(f.controller.link()).unwrap();
        hub.call(f.session.clone(), Operation::Start(f.pane))
            .await
            .unwrap();
        let status = hub
            .call(f.session.clone(), Operation::Status(f.pane))
            .await
            .unwrap();
        let run = Uuid::parse_str(status["run_id"].as_str().unwrap()).unwrap();
        let client = f.clients.register(&f.auth, f.session.clone()).unwrap();
        Self {
            f,
            hub,
            run,
            client,
        }
    }
    fn request(&self) -> Request {
        Request::new(self.f.workspace, self.f.pane, self.run).unwrap()
    }
    fn admission(&self) -> Admission {
        self.f
            .context
            .admit(
                self.f
                    .context
                    .bind(self.f.caller(), self.request())
                    .unwrap(),
            )
            .unwrap()
    }
    fn observe(&self) -> tokio::task::JoinHandle<super::super::Result<Reply>> {
        let admission = self.admission();
        let hub = self.hub.clone();
        tokio::spawn(async move { hub.observe_agent(admission).await })
    }
    async fn observe_fork(&self, reader: &crate::runtime::agents::ForkReader) -> Reply {
        let context = &self.f.context;
        let target = context.bind_fork_read(reader).unwrap();
        let admission = context.admit(target).unwrap();
        self.hub.observe_agent(admission).await.unwrap()
    }
    async fn input(&self, text: &[u8]) {
        self.hub
            .call(
                self.f.session.clone(),
                Operation::Input(
                    self.f.pane,
                    self.run,
                    self.client.grant(&self.f.auth).unwrap(),
                    text.to_vec(),
                ),
            )
            .await
            .unwrap();
    }
    async fn finish(self) {
        self.f.clients.stop();
        self.hub.wait_stopped().await.unwrap();
        self.f.context.resources.shutdown().await.unwrap();
        let Self { f, hub, client, .. } = self;
        drop(client);
        drop(hub);
        f.finish().await;
    }
}

async fn first_notice_owner() -> (Live, BindingRun, PromptActor, PinnedActor, PathBuf) {
    use sodashitsu_agent_observation::{Evidence, Kind};
    let fixture = Fixture::new().await;
    let (launcher, recorded) =
        crate::runtime::test_graph_pty::recording_claude(&fixture.path.join("notice"));
    let live = Live::launch(fixture, launcher).await;
    let reader = live
        .f
        .context
        .fork_input_reader(&live.f.session, live.request(), None)
        .unwrap();
    let (agent, proof) = tokio::time::timeout(Duration::from_secs(7), async {
        loop {
            let target = live.f.context.bind_fork_read(&reader).unwrap();
            let admission = live.f.context.admit(target).unwrap();
            if let Ok(reply) = live.hub.observe_agent(admission).await
                && let Some(agent) = reply.agent()
                && agent.kind() == Kind::Claude
                && agent.evidence() == Evidence::ScreenIdle
                && let Some(proof) = reader.take_input(agent.id())
            {
                break (agent, proof);
            }
            tokio::time::sleep(Duration::from_millis(260)).await;
        }
    })
    .await
    .unwrap();
    let target = live
        .f
        .context
        .bind(live.f.caller(), live.request())
        .unwrap();
    let run = live.hub.binding_scope(target).await.unwrap().run_for_test();
    let actor = PromptActor {
        id: agent.id(),
        kind: Kind::Claude,
        context: live.f.context.clone(),
    };
    (live, run, actor, proof, recorded)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn first_notice_owner_guards_the_real_pty_before_paste_and_enter() {
    use sodashitsu_pty::InputWrite;
    let (live, run, actor, proof, recorded) = first_notice_owner().await;
    let manual_input = run.manual_input_generation();
    let expired = live
        .f
        .clients
        .register(&live.f.auth, live.f.session.clone())
        .unwrap();
    let revoked = expired.grant(&live.f.auth).unwrap();
    drop(expired);
    let deadline = std::time::Instant::now() + Duration::from_secs(4);
    assert_eq!(
        run.fork_notice(
            revoked,
            PromptActor {
                id: actor.id,
                kind: actor.kind,
                context: actor.context.clone(),
            },
            proof.clone(),
            manual_input,
            Arc::from("never write"),
            deadline
        )
        .await,
        InputWrite::Unwritten
    );
    assert!(fs::read(&recorded).unwrap_or_default().is_empty());

    let grant = live.client.grant(&live.f.auth).unwrap();
    let writing = tokio::spawn(async move {
        run.fork_notice(
            grant,
            actor,
            proof,
            manual_input,
            Arc::from("notice body"),
            deadline,
        )
        .await
    });
    let body = b"\x1b[200~notice body\x1b[201~";
    received_prefix(&recorded, body).await;
    live.input(b"manual").await;
    assert_eq!(writing.await.unwrap(), InputWrite::Partial(body.len()));
    let expected = [body.as_slice(), b"manual"].concat();
    received_prefix(&recorded, &expected).await;
    assert_eq!(fs::read(&recorded).unwrap(), expected);
    live.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn first_notice_owner_does_not_write_after_manual_input_is_accepted_before_queueing() {
    use sodashitsu_pty::InputWrite;
    let (live, run, actor, proof, recorded) = first_notice_owner().await;
    let manual_input = run.manual_input_generation();
    live.input(b"manual").await;
    received_prefix(&recorded, b"manual").await;
    let grant = live.client.grant(&live.f.auth).unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(4);
    assert_eq!(
        run.fork_notice(
            grant,
            actor,
            proof,
            manual_input,
            Arc::from("notice body"),
            deadline
        )
        .await,
        InputWrite::Unwritten
    );
    assert_eq!(fs::read(&recorded).unwrap(), b"manual");
    live.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn first_notice_owner_rejects_a_filled_composer_after_the_idle_proof() {
    use sodashitsu_pty::InputWrite;
    let (live, run, actor, proof, recorded) = first_notice_owner().await;
    let manual_input = run.manual_input_generation();
    let write = recorded.with_file_name("next-screen");
    fs::write(
        &write,
        concat!(
            "\x1b[2J\x1b[21;1H────────────────\x1b[22;1H❯\u{a0}prefilled composer",
            "\x1b[23;1H────────────────\x1b[24;1H? for shortcuts\x1b[22;20H",
        ),
    )
    .unwrap();
    fs::rename(write, recorded.with_file_name("screen")).unwrap();
    tokio::time::timeout(Duration::from_secs(4), async {
        loop {
            let pane = live
                .hub
                .call(live.f.session.clone(), Operation::Info(live.f.pane))
                .await
                .unwrap();
            if pane.to_string().contains("prefilled composer") {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(run.manual_input_generation(), manual_input);
    let grant = live.client.grant(&live.f.auth).unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(4);
    assert_eq!(
        run.fork_notice(
            grant,
            actor,
            proof,
            manual_input,
            Arc::from("notice body"),
            deadline
        )
        .await,
        InputWrite::Unwritten
    );
    assert!(fs::read(&recorded).unwrap_or_default().is_empty());
    live.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn first_notice_owner_leaves_enter_unwritten_when_the_connection_or_run_ends() {
    use sodashitsu_pty::InputWrite;
    for end_run in [false, true] {
        let (live, run, actor, proof, recorded) = first_notice_owner().await;
        let initiating = live
            .f
            .clients
            .register(&live.f.auth, live.f.session.clone())
            .unwrap();
        let grant = initiating.grant(&live.f.auth).unwrap();
        let manual_input = run.manual_input_generation();
        let deadline = std::time::Instant::now() + Duration::from_secs(4);
        let writing = tokio::spawn(async move {
            run.fork_notice(
                grant,
                actor,
                proof,
                manual_input,
                Arc::from("notice body"),
                deadline,
            )
            .await
        });
        let body = b"\x1b[200~notice body\x1b[201~";
        received_prefix(&recorded, body).await;
        if end_run {
            let stop = live.client.grant(&live.f.auth).unwrap();
            live.hub
                .call(
                    live.f.session.clone(),
                    Operation::Stop(live.f.pane, live.run, stop),
                )
                .await
                .unwrap();
        } else {
            drop(initiating);
        }
        assert_eq!(writing.await.unwrap(), InputWrite::Partial(body.len()));
        assert_eq!(fs::read(&recorded).unwrap(), body);
        live.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn first_notice_owner_reports_a_partial_receipt_after_the_physical_deadline() {
    use sodashitsu_pty::InputWrite;
    let (live, run, actor, proof, recorded) = first_notice_owner().await;
    let (entered, release) = live
        .hub
        .graph_owner_for_test(live.f.pane)
        .await
        .unwrap()
        .pause_next_graph_receipt(false);
    let manual_input = run.manual_input_generation();
    let grant = live.client.grant(&live.f.auth).unwrap();
    let deadline = std::time::Instant::now() + Duration::from_millis(1800);
    let writing = tokio::spawn(async move {
        run.fork_notice(
            grant,
            actor,
            proof,
            manual_input,
            Arc::from("notice body"),
            deadline,
        )
        .await
    });
    let body = b"\x1b[200~notice body\x1b[201~";
    entered.await.unwrap();
    received_prefix(&recorded, body).await;
    live.input(b"manual").await;
    tokio::time::sleep_until((deadline + Duration::from_millis(50)).into()).await;
    release.send(()).unwrap();
    assert_eq!(writing.await.unwrap(), InputWrite::Partial(body.len()));
    assert_eq!(
        fs::read(&recorded).unwrap(),
        [body.as_slice(), b"manual"].concat()
    );
    live.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn first_notice_owner_reports_missing_confirmation_after_one_physical_write() {
    use sodashitsu_pty::InputWrite;
    let (live, run, actor, proof, recorded) = first_notice_owner().await;
    let manual_input = run.manual_input_generation();
    live.hub
        .graph_owner_for_test(live.f.pane)
        .await
        .unwrap()
        .omit_next_graph_receipt();
    let grant = live.client.grant(&live.f.auth).unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(4);
    assert_eq!(
        run.fork_notice(
            grant,
            actor,
            proof,
            manual_input,
            Arc::from("notice body"),
            deadline
        )
        .await,
        InputWrite::Unknown
    );
    let once = b"\x1b[200~notice body\x1b[201~\r";
    received_prefix(&recorded, once).await;
    assert_eq!(fs::read(&recorded).unwrap(), once);
    live.finish().await;
}
async fn value(task: tokio::task::JoinHandle<super::super::Result<Reply>>) -> Reply {
    tokio::time::timeout(Duration::from_secs(4), task)
        .await
        .unwrap()
        .unwrap()
        .unwrap()
}
async fn settled(l: &Live) {
    tokio::time::timeout(Duration::from_secs(4), async {
        while l.f.context.resources.admitted() != 0 || l.f.context.resources.in_flight() != 0 {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    })
    .await
    .unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_hub_owner_observes_native_identity_without_input_grant_and_reuses_only_current_uuid()
 {
    let l = Live::new(true).await;
    let first = value(l.observe()).await;
    assert_eq!(first.status(), AgentStatus::Observed);
    let agent = first.agent().unwrap();
    assert_eq!(agent.kind(), sodashitsu_agent_observation::Kind::Claude);
    assert_eq!(agent.state(), sodashitsu_agent_observation::State::Unknown);
    tokio::time::sleep(Duration::from_millis(260)).await;
    let second = value(l.observe()).await;
    assert_eq!(second.agent().unwrap().id(), agent.id());
    l.finish().await;
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn unrecognized_shell_is_not_agent_absence_or_idle() {
    let l = Live::new(false).await;
    let reply = value(l.observe()).await;
    assert_eq!(reply.status(), AgentStatus::Unrecognized);
    assert!(reply.agent().is_none());
    l.finish().await;
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn same_run_start_interval_rejects_without_second_physical_read() {
    let l = Live::new(true).await;
    let before = Instant::now();
    let first = value(l.observe()).await;
    let second = l.observe().await.unwrap();
    let reads = l.f.context.resources.reads();
    l.finish().await;
    assert_eq!(first.status(), AgentStatus::Observed);
    assert!(matches!(second, Err(Failure::Busy)));
    assert_eq!(reads, 1);
    assert!(before.elapsed() < Duration::from_secs(3));
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn physical_worker_does_not_block_hub_or_pty_input_output_and_late_screen_is_discarded() {
    let l = Live::new(true).await;
    let (gate, release) = Gate::new();
    l.f.context.resources.gate(gate.clone());
    let observing = l.observe();
    gate.entered().await;
    l.input(b"fixture output\n").await;
    tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            let info = l
                .hub
                .call(l.f.session.clone(), Operation::Info(l.f.pane))
                .await
                .unwrap();
            if serde_json::to_string(&info)
                .unwrap()
                .contains("fixture output")
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    })
    .await
    .unwrap();
    release.send(()).unwrap();
    let reply = value(observing).await;
    let admitted = l.f.context.resources.admitted();
    l.finish().await;
    assert_eq!(reply.status(), AgentStatus::Stale);
    assert!(reply.agent().is_none());
    assert_eq!(admitted, 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn fork_readiness_keeps_physical_identity_across_an_ordinary_stale_sample_without_touching_login()
 {
    let l = Live::new(true).await;
    let last_seen = l.f.auth.session_last_seen_for_test(&l.f.session).unwrap();
    tokio::time::sleep(Duration::from_millis(5)).await;
    let reader =
        l.f.context
            .fork_reader(&l.f.session, l.request(), None)
            .unwrap();
    let first = l.observe_fork(&reader).await.agent().unwrap();
    assert_eq!(
        l.f.auth.session_last_seen_for_test(&l.f.session),
        Some(last_seen)
    );

    tokio::time::sleep(Duration::from_millis(260)).await;
    let (gate, release) = Gate::new();
    l.f.context.resources.gate(gate.clone());
    let observing = l.observe();
    gate.entered().await;
    l.input(b"fork observation invalidation\n").await;
    tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            let pane = l
                .hub
                .call(l.f.session.clone(), Operation::Info(l.f.pane))
                .await
                .unwrap();
            if pane.to_string().contains("fork observation invalidation") {
                break;
            }
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    })
    .await
    .unwrap();
    release.send(()).unwrap();
    assert_eq!(value(observing).await.status(), AgentStatus::Stale);
    let last_seen = l.f.auth.session_last_seen_for_test(&l.f.session).unwrap();
    tokio::time::sleep(Duration::from_millis(260)).await;
    let second = l.observe_fork(&reader).await.agent().unwrap();
    assert_eq!(
        second.id(),
        first.id(),
        "the same foreground process changed readiness identity"
    );
    assert_eq!(
        l.f.auth.session_last_seen_for_test(&l.f.session),
        Some(last_seen)
    );
    l.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn first_notice_keeps_the_same_process_after_a_stale_input_sample_without_touching_login() {
    let (live, _, _, _, _) = first_notice_owner().await;
    let reader = live
        .f
        .context
        .fork_input_reader(&live.f.session, live.request(), None)
        .unwrap();
    let first_seen = live
        .f
        .auth
        .session_last_seen_for_test(&live.f.session)
        .unwrap();
    tokio::time::sleep(Duration::from_millis(260)).await;
    let first = live.observe_fork(&reader).await.agent().unwrap();
    assert!(reader.take_input(first.id()).is_some());
    assert_eq!(
        live.f.auth.session_last_seen_for_test(&live.f.session),
        Some(first_seen)
    );

    tokio::time::sleep(Duration::from_millis(260)).await;
    let (gate, release) = Gate::new();
    live.f.context.resources.gate(gate.clone());
    let target = live.f.context.bind_fork_read(&reader).unwrap();
    let admission = live.f.context.admit(target).unwrap();
    let hub = live.hub.clone();
    let observing = tokio::spawn(async move { hub.observe_agent(admission).await });
    gate.entered().await;
    live.input(b"physical observation changed\n").await;
    release.send(()).unwrap();
    assert_eq!(value(observing).await.status(), AgentStatus::Stale);

    let after_input = live
        .f
        .auth
        .session_last_seen_for_test(&live.f.session)
        .unwrap();
    tokio::time::sleep(Duration::from_millis(260)).await;
    let second = live.observe_fork(&reader).await.agent().unwrap();
    assert_eq!(second.id(), first.id());
    assert!(reader.take_input(second.id()).is_some());
    assert_eq!(
        live.f.auth.session_last_seen_for_test(&live.f.session),
        Some(after_input)
    );
    live.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn observer_abort_does_not_release_actual_io_and_followup_is_busy_until_settlement() {
    let l = Live::new(true).await;
    let (gate, release) = Gate::new();
    l.f.context.resources.gate(gate.clone());
    let observing = l.observe();
    gate.entered().await;
    observing.abort();
    let _ = observing.await;
    let second = l.observe().await.unwrap();
    let in_flight = l.f.context.resources.in_flight();
    release.send(()).unwrap();
    settled(&l).await;
    l.finish().await;
    assert!(matches!(second, Err(Failure::Busy)));
    assert_eq!(in_flight, 1);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn owner_soft_deadline_replies_stale_but_holds_real_io_until_settled() {
    let l = Live::new(true).await;
    let (gate, release) = Gate::new();
    l.f.context.resources.gate(gate.clone());
    let observing = l.observe();
    gate.entered().await;
    tokio::time::sleep(Duration::from_millis(1100)).await;
    let replied = observing.is_finished();
    let physical = l.f.context.resources.in_flight();
    let admitted = l.f.context.resources.admitted();
    release.send(()).unwrap();
    let reply = value(observing).await;
    settled(&l).await;
    l.finish().await;
    assert!(
        replied,
        "soft deadline did not settle the observer before physical IO"
    );
    assert_eq!(reply.status(), AgentStatus::Stale);
    assert_eq!((physical, admitted), (1, 1));
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn stop_waits_for_real_worker_while_hub_runtime_stop_is_independent() {
    let l = Live::new(true).await;
    let mut actual_exit = l.hub.exit_observer_for_test(l.f.pane).await;
    let (gate, release) = Gate::new();
    l.f.context.resources.gate(gate.clone());
    let observing = l.observe();
    gate.entered().await;
    l.f.clients.stop();
    let hub = l.hub.clone();
    let stopping = tokio::spawn(async move { hub.wait_stopped().await });
    let report = tokio::time::timeout(Duration::from_secs(4), actual_exit.wait())
        .await
        .unwrap()
        .unwrap();
    tokio::time::sleep(Duration::from_millis(30)).await;
    let early = stopping.is_finished();
    let result = observing.await.unwrap();
    let physical = l.f.context.resources.in_flight();
    release.send(()).unwrap();
    stopping.await.unwrap().unwrap();
    l.f.context.resources.shutdown().await.unwrap();
    let Live { f, hub, client, .. } = l;
    drop(client);
    drop(hub);
    f.finish().await;
    assert!(report.leader_reaped && report.io_drained && !report.timed_out);
    assert!(
        !early,
        "actual PTY finished but accepted observation IO has not settled"
    );
    assert!(matches!(result, Err(Failure::Cancelled)));
    assert_eq!(physical, 1);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn current_run_rejects_previous_or_fabricated_run_before_physical_read() {
    let l = Live::new(true).await;
    let wrong = Request::new(l.f.workspace, l.f.pane, new_id().unwrap()).unwrap();
    let admission =
        l.f.context
            .admit(l.f.context.bind(l.f.caller(), wrong).unwrap())
            .unwrap();
    let result = l.hub.observe_agent(admission).await;
    let reads = l.f.context.resources.reads();
    l.finish().await;
    assert!(matches!(result, Err(Failure::Changed)));
    assert_eq!(reads, 0);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn different_native_context_is_rejected_at_hub_without_physical_io() {
    let l = Live::new(true).await;
    let other = Fixture::new().await;
    let result = l.hub.observe_agent(other.admission()).await;
    let reads = l.f.context.resources.reads();
    other.finish().await;
    l.finish().await;
    assert!(matches!(result, Err(Failure::Unauthorized)));
    assert_eq!(reads, 0);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_sample_is_not_adopted_after_logout_or_project_epoch_change() {
    for project in [false, true] {
        let l = Live::new(true).await;
        let (gate, release) = Gate::new();
        l.f.context.resources.after_sample_gate(gate.clone());
        let observing = l.observe();
        gate.entered().await;
        if project {
            l.f.publish(|snapshot| {
                snapshot.workspaces[0].project_dir = Some("/fixture-new-project".into())
            });
        } else {
            auth_command(
                &l.f.auth,
                Command::Logout {
                    session_id: l.f.session.clone(),
                },
            )
            .await
            .unwrap();
        }
        release.send(()).unwrap();
        let result = observing.await.unwrap();
        l.finish().await;
        if project {
            assert!(matches!(result, Err(Failure::Changed)));
        } else {
            assert!(matches!(result, Err(Failure::Unauthorized)));
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn terminal_resize_during_physical_sample_rejects_captured_screen() {
    let l = Live::new(true).await;
    let (gate, release) = Gate::new();
    l.f.context.resources.gate(gate.clone());
    let observing = l.observe();
    gate.entered().await;
    l.hub
        .call(
            l.f.session.clone(),
            Operation::Resize(
                l.f.pane,
                l.run,
                l.client.grant(&l.f.auth).unwrap(),
                Geometry {
                    cols: 90,
                    rows: 30,
                    ..Geometry::default()
                },
            ),
        )
        .await
        .unwrap();
    release.send(()).unwrap();
    let reply = value(observing).await;
    l.finish().await;
    assert_eq!(reply.status(), AgentStatus::Stale);
    assert!(reply.agent().is_none());
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn stopped_actual_run_reports_not_running_and_restart_rejects_old_run() {
    let mut l = Live::new(true).await;
    let first = value(l.observe()).await;
    l.hub
        .call(
            l.f.session.clone(),
            Operation::Stop(l.f.pane, l.run, l.client.grant(&l.f.auth).unwrap()),
        )
        .await
        .unwrap();
    let stopped = value(l.observe()).await;
    let reads = l.f.context.resources.reads();
    l.hub
        .call(l.f.session.clone(), Operation::Start(l.f.pane))
        .await
        .unwrap();
    let old = l.observe().await.unwrap();
    let status = l
        .hub
        .call(l.f.session.clone(), Operation::Status(l.f.pane))
        .await
        .unwrap();
    let newrun = Uuid::parse_str(status["run_id"].as_str().unwrap()).unwrap();
    assert_ne!(newrun, l.run);
    l.run = newrun;
    let fresh = value(l.observe()).await;
    l.finish().await;
    assert_eq!(stopped.status(), AgentStatus::NotRunning);
    assert!(stopped.agent().is_none());
    assert_eq!(reads, 1);
    assert!(matches!(old, Err(Failure::Changed)));
    assert_ne!(fresh.agent().unwrap().id(), first.agent().unwrap().id());
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn expired_identity_is_forgotten_without_any_background_process_reads() {
    let l = Live::new(true).await;
    let first = value(l.observe()).await;
    let status = l
        .hub
        .call(l.f.session.clone(), Operation::Status(l.f.pane))
        .await
        .unwrap();
    let owned = status["pid"].as_u64().unwrap();
    // Count only directory pins for this private owned fixture; never log fd numbers/paths.
    let pins = || {
        fs::read_dir("/proc/self/fd")
            .unwrap()
            .filter_map(|entry| fs::read_link(entry.ok()?.path()).ok())
            .filter(|path| *path == PathBuf::from(format!("/proc/{owned}")))
            .count()
    };
    let before = pins();
    tokio::time::sleep(Duration::from_millis(5100)).await;
    let expired = pins();
    let reads = l.f.context.resources.reads();
    let second = value(l.observe()).await;
    l.finish().await;
    assert_eq!(reads, 1);
    assert_eq!(
        (before, expired),
        (2, 1),
        "expired tracker must release its process directory pin without a new request"
    );
    assert_ne!(first.agent().unwrap().id(), second.agent().unwrap().id());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn deleted_source_target_is_not_published_from_surviving_owned_slot() {
    let l = Live::new(true).await;
    let (gate, release) = Gate::new();
    l.f.context.resources.after_sample_gate(gate.clone());
    let observing = l.observe();
    gate.entered().await;
    l.f.publish(|snapshot| {
        snapshot.workspaces.clear();
        snapshot.focus = None;
    });
    release.send(()).unwrap();
    let result = observing.await.unwrap();
    l.finish().await;
    assert!(matches!(result, Err(Failure::NotFound)));
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn worker_fault_closes_actual_runtime_and_drains_owned_observation() {
    let l = Live::new(true).await;
    let (gate, release) = Gate::new();
    gate.panic.store(true, Ordering::Release);
    l.f.context.resources.gate(gate.clone());
    let observing = l.observe();
    gate.entered().await;
    release.send(()).unwrap();
    let result = observing.await.unwrap();
    tokio::time::timeout(Duration::from_secs(4), l.hub.wait_stopped())
        .await
        .unwrap()
        .unwrap();
    let fault = l.f.clients.status();
    l.f.context.resources.shutdown().await.unwrap();
    let Live { f, hub, client, .. } = l;
    drop(hub);
    drop(client);
    f.finish().await;
    assert!(matches!(
        result,
        Err(Failure::Internal | Failure::Cancelled)
    ));
    assert_eq!(fault, Status::Fault);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn settled_physical_sample_retains_admission_until_owner_publication() {
    let l = Live::new(true).await;
    let gate = AdoptionGate::new();
    *l.f.context.resources.adoption.lock().unwrap() = Some(gate.clone());
    let observing = l.observe();
    gate.entered().await;
    let counts = (
        l.f.context.resources.in_flight(),
        l.f.context.resources.admitted(),
    );
    let status = l
        .hub
        .call(l.f.session.clone(), Operation::Status(l.f.pane))
        .await
        .unwrap();
    gate.release();
    let result = value(observing).await;
    l.finish().await;
    assert_eq!(counts, (0, 1));
    assert_eq!(status["status"], "running");
    assert_eq!(result.status(), AgentStatus::Observed);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn final_owner_publication_rechecks_auth_project_membership_and_pending_source() {
    for variant in 0..4 {
        let l = Live::new(true).await;
        let gate = AdoptionGate::new();
        *l.f.context.resources.adoption.lock().unwrap() = Some(gate.clone());
        let observing = l.observe();
        gate.entered().await;
        assert_eq!(l.f.context.resources.in_flight(), 0);
        let mut publication = None;
        match variant {
            0 => {
                auth_command(
                    &l.f.auth,
                    Command::Logout {
                        session_id: l.f.session.clone(),
                    },
                )
                .await
                .unwrap();
            }
            1 => l.f.publish(|snapshot| {
                snapshot.workspaces[0].project_dir = Some("/private-final-pj".into())
            }),
            2 => l.f.publish(|snapshot| {
                snapshot.workspaces.clear();
                snapshot.focus = None;
            }),
            _ => publication = Some(l.f.source.block_publication_for_test()),
        }
        gate.release();
        let result = observing.await.unwrap();
        drop(publication);
        l.finish().await;
        assert!(matches!(
            result,
            Err(Failure::Unauthorized | Failure::Changed | Failure::NotFound)
        ));
    }
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn in_flight_run_stays_busy_after_minimum_interval_without_extra_io() {
    let l = Live::new(true).await;
    let (gate, release) = Gate::new();
    l.f.context.resources.gate(gate.clone());
    let observing = l.observe();
    gate.entered().await;
    tokio::time::sleep(Duration::from_millis(270)).await;
    let second = l.observe().await.unwrap();
    let count = l.f.context.resources.in_flight();
    release.send(()).unwrap();
    let first = observing.await.unwrap();
    l.finish().await;
    assert!(matches!(second, Err(Failure::Busy)));
    assert_eq!(count, 1);
    assert!(first.is_ok());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_pty_glyphs_and_cursor_reach_codex_screen_evidence_without_raw_screen_in_reply() {
    let l = Live::mode(true, true).await;
    // Wait for the private launcher's exec to the native fixture, never a real model CLI.
    tokio::time::timeout(Duration::from_secs(4), async {
        loop {
            let reply = value(l.observe()).await;
            if reply
                .agent()
                .is_some_and(|agent| agent.kind() == sodashitsu_agent_observation::Kind::Codex)
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(260)).await;
        }
    })
    .await
    .unwrap();
    l.input("\x1b[2J\x1b[22;1H› \x1b[23;1H  ? for shortcuts\x1b[22;3H".as_bytes())
        .await;
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            let info = l
                .hub
                .call(l.f.session.clone(), Operation::Info(l.f.pane))
                .await
                .unwrap();
            if serde_json::to_string(&info)
                .unwrap()
                .contains("for shortcuts")
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    })
    .await
    .unwrap();
    tokio::time::sleep(Duration::from_millis(260)).await;
    let reply = value(l.observe()).await;
    let encoded = String::from_utf8(reply.encode().unwrap()).unwrap();
    l.finish().await;
    let agent = reply.agent().unwrap();
    assert_eq!(agent.state(), sodashitsu_agent_observation::State::Idle);
    assert_eq!(
        agent.evidence(),
        sodashitsu_agent_observation::Evidence::ScreenIdle
    );
    assert!(!encoded.contains("for shortcuts"));
    assert!(!encoded.contains("pid"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_foreground_change_after_physical_settlement_discards_old_sample() {
    use std::os::unix::fs::PermissionsExt;
    let f = Fixture::new().await;
    let native = f.path.join("claude");
    fs::copy("/bin/bash", &native).unwrap();
    let trigger = f.path.join("foreground-trigger");
    let launcher = f.path.join("foreground-fixture");
    fs::write(
        &launcher,
        format!(
            "#!{}\nset -m\nwhile [[ ! -f '{}' ]]; do read -r -t 0.01; done\n/bin/sleep 60\n",
            native.display(),
            trigger.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&launcher, fs::Permissions::from_mode(0o700)).unwrap();
    let l = Live::launch(f, launcher).await;
    let gate = AdoptionGate::new();
    *l.f.context.resources.adoption.lock().unwrap() = Some(gate.clone());
    let observing = l.observe();
    gate.entered().await;
    let status = l
        .hub
        .call(l.f.session.clone(), Operation::Status(l.f.pane))
        .await
        .unwrap();
    let owned = status["pid"].as_u64().unwrap();
    fs::write(&trigger, b"go").unwrap();
    // The only proc path inspected here is this private owned fixture's PID.
    let changed = tokio::time::timeout(Duration::from_millis(500), async {
        loop {
            let stat = fs::read_to_string(format!("/proc/{owned}/stat")).unwrap();
            let fields: Vec<_> = stat[stat.rfind(')').unwrap() + 1..]
                .split_whitespace()
                .collect();
            if fields[2] != fields[5] {
                break;
            }
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    })
    .await
    .is_ok();
    gate.release();
    let reply = value(observing).await;
    l.finish().await;
    assert!(changed, "private foreground group did not change");
    assert_eq!(reply.status(), AgentStatus::Stale);
    assert!(reply.agent().is_none());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn rejected_capture_clears_previous_identity_before_next_positive_observation() {
    let l = Live::new(true).await;
    let first = value(l.observe()).await;
    tokio::time::sleep(Duration::from_millis(260)).await;
    let (gate, release) = Gate::new();
    l.f.context.resources.gate(gate.clone());
    let observing = l.observe();
    gate.entered().await;
    l.input(b"changed screen\n").await;
    release.send(()).unwrap();
    let rejected = value(observing).await;
    tokio::time::sleep(Duration::from_millis(260)).await;
    let next = value(l.observe()).await;
    l.finish().await;
    assert_eq!(rejected.status(), AgentStatus::Stale);
    assert_ne!(first.agent().unwrap().id(), next.agent().unwrap().id());
}

async fn two_panes() -> (Live, Uuid, Uuid) {
    let f = Fixture::new().await;
    let other = Workspace::single(f.path.to_str().unwrap().into(), "/bin/cat".into()).unwrap();
    let other_pane = other.tabs[0].panes[0].id;
    f.publish(|snapshot| snapshot.workspaces.push(other));
    let program = f.path.join("claude");
    fs::copy("/bin/cat", &program).unwrap();
    let l = Live::launch(f, program).await;
    l.hub
        .call(l.f.session.clone(), Operation::Start(other_pane))
        .await
        .unwrap();
    let status = l
        .hub
        .call(l.f.session.clone(), Operation::Status(other_pane))
        .await
        .unwrap();
    let other_run = Uuid::parse_str(status["run_id"].as_str().unwrap()).unwrap();
    (l, other_pane, other_run)
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn retained_pane_stop_does_not_block_other_pane_or_runtime_stop_when_observation_io_stalls() {
    let (l, other, _) = two_panes().await;
    let mut first_exit = l.hub.exit_observer_for_test(l.f.pane).await;
    let mut other_exit = l.hub.exit_observer_for_test(other).await;
    let (gate, release) = Gate::new();
    l.f.context.resources.gate(gate.clone());
    let observing = l.observe();
    gate.entered().await;
    let hub = l.hub.clone();
    let session = l.f.session.clone();
    let pane = l.f.pane;
    let run = l.run;
    let grant = l.client.grant(&l.f.auth).unwrap();
    let stopping =
        tokio::spawn(async move { hub.call(session, Operation::Stop(pane, run, grant)).await });
    let first_done = tokio::time::timeout(Duration::from_secs(3), first_exit.wait()).await;
    let hub = l.hub.clone();
    let session = l.f.session.clone();
    let mut closed_info =
        tokio::spawn(async move { hub.call(session, Operation::Info(pane)).await });
    let info_result = tokio::time::timeout(Duration::from_millis(150), &mut closed_info).await;
    let info_busy = matches!(&info_result, Ok(Ok(Err(crate::runtime::Error::Busy))));
    let info_finished = info_result.is_ok();
    let hub = l.hub.clone();
    let session = l.f.session.clone();
    let grant = l.client.grant(&l.f.auth).unwrap();
    let mut closed_render =
        tokio::spawn(async move { hub.observe(session, pane, run, grant).await });
    let render_result = tokio::time::timeout(Duration::from_millis(150), &mut closed_render).await;
    let render_busy = matches!(&render_result, Ok(Ok(Err(crate::runtime::Error::Busy))));
    let render_finished = render_result.is_ok();
    let hub = l.hub.clone();
    let session = l.f.session.clone();
    let mut other_status =
        tokio::spawn(async move { hub.call(session, Operation::Status(other)).await });
    let other_result = tokio::time::timeout(Duration::from_millis(300), &mut other_status).await;
    let responsive = matches!(&other_result, Ok(Ok(Ok(_))));
    let other_finished = other_result.is_ok();
    let stop_pending = !stopping.is_finished();
    l.f.clients.stop();
    let second_done = tokio::time::timeout(Duration::from_millis(700), other_exit.wait())
        .await
        .is_ok();
    release.send(()).unwrap();
    let _ = observing.await;
    let stopped = stopping.await.unwrap();
    if !info_finished {
        let _ = closed_info.await;
    }
    if !render_finished {
        let _ = closed_render.await;
    }
    if !other_finished {
        let _ = other_status.await;
    }
    l.hub.wait_stopped().await.unwrap();
    l.f.context.resources.shutdown().await.unwrap();
    let Live { f, hub, client, .. } = l;
    drop(hub);
    drop(client);
    f.finish().await;
    assert!(info_busy, "closed Info waited on observation IO inside Hub");
    assert!(
        render_busy,
        "closed render waited on observation IO inside Hub"
    );
    assert!(first_done.is_ok());
    assert!(responsive, "one pane stop blocked the shared Hub");
    assert!(
        stop_pending,
        "stop acknowledged before actual observation IO settled"
    );
    assert!(
        second_done,
        "runtime stop was blocked behind another pane's observation IO"
    );
    assert!(stopped.is_ok());
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn deletion_and_topology_close_stay_busy_without_blocking_hub_or_publishing_unsettled_removal()
 {
    for topology in [false, true] {
        let (l, other, _) = two_panes().await;
        let (gate, release) = Gate::new();
        l.f.context.resources.gate(gate.clone());
        let observing = l.observe();
        gate.entered().await;
        let operation = if topology {
            Operation::Edit(sodashitsu_domain::Edit::ClosePane { pane_id: l.f.pane })
        } else {
            Operation::Remove(l.f.workspace)
        };
        let hub = l.hub.clone();
        let session = l.f.session.clone();
        let mut removing = tokio::spawn(async move { hub.call(session, operation).await });
        let outcome = tokio::time::timeout(Duration::from_millis(300), &mut removing).await;
        let responsive = outcome.is_ok();
        let unchanged =
            l.f.source
                .current()
                .unwrap()
                .snapshot()
                .workspaces
                .iter()
                .any(|w| w.id == l.f.workspace);
        release.send(()).unwrap();
        let _ = observing.await;
        let result = match outcome {
            Ok(result) => result.unwrap(),
            Err(_) => removing.await.unwrap(),
        };
        let other_ok = l
            .hub
            .call(l.f.session.clone(), Operation::Status(other))
            .await
            .is_ok();
        l.finish().await;
        assert!(
            responsive,
            "removal waited for physical observation IO inside Hub"
        );
        assert!(matches!(result, Err(crate::runtime::Error::Busy)));
        assert!(unchanged);
        assert!(other_ok);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cancelled_stop_caller_keeps_owned_completion_and_repeated_stop_does_not_add_waiters() {
    let (l, other, _) = two_panes().await;
    let mut actual_exit = l.hub.exit_observer_for_test(l.f.pane).await;
    let (gate, release) = Gate::new();
    l.f.context.resources.gate(gate.clone());
    let observing = l.observe();
    gate.entered().await;
    let hub = l.hub.clone();
    let session = l.f.session.clone();
    let pane = l.f.pane;
    let run = l.run;
    let grant = l.client.grant(&l.f.auth).unwrap();
    let first =
        tokio::spawn(async move { hub.call(session, Operation::Stop(pane, run, grant)).await });
    let report = tokio::time::timeout(Duration::from_secs(3), actual_exit.wait())
        .await
        .unwrap()
        .unwrap();
    first.abort();
    let _ = first.await;
    let hub = l.hub.clone();
    let session = l.f.session.clone();
    let grant = l.client.grant(&l.f.auth).unwrap();
    let mut repeated =
        tokio::spawn(async move { hub.call(session, Operation::Stop(pane, run, grant)).await });
    let response = tokio::time::timeout(Duration::from_millis(200), &mut repeated).await;
    let immediate = response.is_ok();
    let other_alive = l
        .hub
        .call(l.f.session.clone(), Operation::Status(other))
        .await
        .is_ok();
    release.send(()).unwrap();
    let _ = observing.await;
    let result = match response {
        Ok(result) => result.unwrap(),
        Err(_) => repeated.await.unwrap(),
    };
    l.finish().await;
    assert!(report.leader_reaped);
    assert!(immediate);
    assert!(other_alive);
    assert!(matches!(result, Err(crate::runtime::Error::Busy)));
}

async fn owner_graph_patch(live: &Live, revision: u64, operations: Vec<serde_json::Value>) {
    let patch = serde_json::from_value(serde_json::json!({
        "base_revision": revision,
        "operations": operations,
    }))
    .unwrap();
    let grant = live.client.grant(&live.f.auth).unwrap();
    let result = live
        .hub
        .graph_settings(
            grant,
            GraphSettingsRequest::Update {
                patch,
                deadline: Instant::now() + Duration::from_secs(4),
            },
        )
        .await
        .unwrap();
    assert_eq!(result["revision"], revision + 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn owner_graph_discards_in_flight_observation_on_disable_and_reenable() {
    let (live, other, other_run) = two_panes().await;
    // This test drives the ordinary observer explicitly. The adjacent test
    // exercises the scheduling and physical slot with the real automatic path.
    let _background = live.f.context.resources.hold_graph_slot_for_test();
    assert_eq!(live.f.context.resources.reads(), 0);
    let owner = live.hub.graph_owner_for_test(live.f.pane).await.unwrap();
    let peer = live.hub.graph_owner_for_test(other).await.unwrap();
    owner_graph_patch(&live, 0, vec![serde_json::json!({
        "op":"add","from":live.f.pane,"to":other,"limit":10,
        "rule":{"kind":"trigger","on":"done","prompt":"続けて","output_lines":null,"when_busy":"wait"},
    })]).await;
    assert_eq!(owner.selection(), (1, true));
    assert_eq!(peer.selection(), (1, true));
    assert_eq!(live.f.context.resources.reads(), 0);

    let initial = value(live.observe()).await;
    let agent = initial.agent().unwrap();
    assert_eq!(owner.state().await.unwrap().agent_id, agent.id());
    tokio::time::sleep(Duration::from_millis(260)).await;

    let gate = AdoptionGate::new();
    *live.f.context.resources.adoption.lock().unwrap() = Some(gate.clone());
    let observing = live.observe();
    gate.entered().await;
    owner_graph_patch(
        &live,
        1,
        vec![serde_json::json!({"op":"pause_all","paused":true})],
    )
    .await;
    assert_eq!(owner.selection(), (2, false));
    assert_eq!(owner.state().await, None);
    owner_graph_patch(
        &live,
        2,
        vec![serde_json::json!({"op":"pause_all","paused":false})],
    )
    .await;
    assert_eq!(owner.selection(), (3, true));
    assert_eq!(owner.state().await, None);

    let bytes = b"GRAPH_OWNER_INPUT\n";
    let source = live.client.grant(&live.f.auth).unwrap();
    let input = live
        .hub
        .call(
            live.f.session.clone(),
            Operation::Input(other, other_run, source, bytes.to_vec()),
        )
        .await
        .unwrap();
    assert_eq!(input["accepted_bytes"], bytes.len());
    gate.release();
    let ordinary = value(observing).await;
    assert_eq!(ordinary.status(), AgentStatus::Observed);
    assert_eq!(ordinary.agent().unwrap().id(), agent.id());
    assert_eq!(owner.state().await, None);

    tokio::time::sleep(Duration::from_millis(260)).await;
    let fresh = value(live.observe()).await;
    let adopted = owner.state().await.unwrap();
    assert_eq!(adopted.run_id, live.run);
    assert_eq!(adopted.agent_id, fresh.agent().unwrap().id());
    assert_eq!(adopted.completed, 0);
    assert_eq!(live.f.context.resources.reads(), 3);
    live.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn owner_graph_loads_saved_scope_on_startup_and_malformed_graph_remains_local() {
    use std::os::unix::fs::PermissionsExt;
    for valid in [true, false] {
        let f = Fixture::new().await;
        let other = Workspace::single(f.path.to_str().unwrap().into(), "/bin/cat".into()).unwrap();
        let other_pane = other.tabs[0].panes[0].id;
        f.publish(|snapshot| snapshot.workspaces.push(other));
        let path = f.path.join("state/graph-links.json");
        let bytes = if valid {
            serde_json::to_vec(&serde_json::json!({
                "schema_version":1,"revision":4,"paused":false,
                "links":[{
                    "id":new_id().unwrap(),"from":f.pane,"to":other_pane,"limit":5,"paused":false,
                    "rule":{"kind":"trigger","on":"done","prompt":"続けて","output_lines":null,"when_busy":"wait"},
                }],
            })).unwrap()
        } else {
            b"{\"schema_version\":0}".to_vec()
        };
        fs::write(&path, &bytes).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        let program = f.path.join("claude");
        fs::copy("/bin/cat", &program).unwrap();
        let live = Live::launch(f, program).await;
        let first = live.hub.graph_owner_for_test(live.f.pane).await.unwrap();
        assert_eq!(first.selection(), (u64::from(valid), valid));
        assert!(live.hub.graph_owner_for_test(other_pane).await.is_none());
        if valid {
            tokio::time::timeout(Duration::from_secs(3), async {
                loop {
                    if let Some(state) = first.state().await {
                        assert_eq!(state.run_id, live.run);
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            })
            .await
            .unwrap();
            assert!(live.f.context.resources.reads() > 0);
        } else {
            assert_eq!(live.f.context.resources.reads(), 0);
            let normal = value(live.observe()).await;
            assert_eq!(normal.status(), AgentStatus::Observed);
            assert!(first.state().await.is_none());
        }
        live.input(b"normal startup terminal input\n").await;
        assert_eq!(fs::read(path).unwrap(), bytes);
        live.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn automatic_graph_holds_physical_slot_and_rejects_an_old_generation() {
    let (live, other, other_run) = two_panes().await;
    let resources = &live.f.context.resources;
    let owner = live.hub.graph_owner_for_test(live.f.pane).await.unwrap();
    let peer = live.hub.graph_owner_for_test(other).await.unwrap();
    let (gate, release) = Gate::new();
    resources.after_sample_gate(gate.clone());
    owner_graph_patch(&live, 0, vec![serde_json::json!({
        "op":"add","from":live.f.pane,"to":other,"limit":10,
        "rule":{"kind":"trigger","on":"done","prompt":"続けて","output_lines":null,"when_busy":"wait"},
    })]).await;
    gate.entered().await;
    assert_eq!(resources.admitted(), 1);
    let (other_target, other_request, input_bytes) = if live.f.pane < other {
        let current = live.f.source.current().unwrap();
        let workspace = current
            .snapshot()
            .workspaces
            .iter()
            .find(|workspace| {
                workspace
                    .tabs
                    .iter()
                    .any(|tab| tab.panes.iter().any(|p| p.id == other))
            })
            .unwrap();
        (
            other,
            Request::new(workspace.id, other, other_run).unwrap(),
            b"PEER_GRAPH_INPUT
",
        )
    } else {
        (
            live.f.pane,
            live.request(),
            b"PEER_GRAPH_INPUT
",
        )
    };
    let target = live.f.context.bind(live.f.caller(), other_request).unwrap();
    let admission = live.f.context.admit(target).unwrap();
    let ordinary = live.hub.observe_agent(admission).await.unwrap();
    let expected = if other_target == other {
        AgentStatus::Unrecognized
    } else {
        AgentStatus::Observed
    };
    assert_eq!(ordinary.status(), expected);
    let grant = live.client.grant(&live.f.auth).unwrap();
    let input = live
        .hub
        .call(
            live.f.session.clone(),
            Operation::Input(
                other_target,
                other_request.run_id(),
                grant,
                input_bytes.to_vec(),
            ),
        )
        .await
        .unwrap();
    assert_eq!(input["accepted_bytes"], input_bytes.len());
    assert_eq!(resources.reads(), 2);

    owner_graph_patch(
        &live,
        1,
        vec![serde_json::json!({"op":"pause_all","paused":true})],
    )
    .await;
    owner_graph_patch(
        &live,
        2,
        vec![serde_json::json!({"op":"pause_all","paused":false})],
    )
    .await;
    assert_eq!(owner.state().await, None);
    assert_eq!(peer.state().await, None);
    // The existing owner deadline fires before the blocked physical worker settles.
    tokio::time::sleep(Duration::from_millis(1250)).await;
    assert_eq!(resources.reads(), 2);
    assert_eq!(resources.in_flight(), 1);
    assert!(resources.graph_slot_in_use_for_test());
    assert_eq!(owner.state().await, None);
    assert_eq!(peer.state().await, None);

    release.send(()).unwrap();
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            if let Some(state) = owner.state().await {
                assert_eq!(state.run_id, live.run);
                assert_eq!(state.completed, 0);
                assert!(resources.reads() > 2);
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    live.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn automatic_graph_observes_a_real_working_to_idle_transition() {
    use sodashitsu_agent_observation::Evidence;

    let live = Live::mode(true, true).await;
    let result = live
        .hub
        .call(
            live.f.session.clone(),
            Operation::Create {
                cwd: live.f.path.to_str().unwrap().into(),
                shell: "/bin/cat".into(),
            },
        )
        .await
        .unwrap();
    let other: Uuid = serde_json::from_value(result["pane_id"].clone()).unwrap();
    owner_graph_patch(&live, 0, vec![serde_json::json!({
        "op":"add","from":live.f.pane,"to":other,"limit":10,
        "rule":{"kind":"trigger","on":"done","prompt":"続けて","output_lines":null,"when_busy":"wait"},
    })]).await;
    let owner = live.hub.graph_owner_for_test(live.f.pane).await.unwrap();
    let idle = "\x1b[2J\x1b[22;1H› \x1b[23;1H  ? for shortcuts\x1b[22;3H";
    live.input(idle.as_bytes()).await;
    let baseline = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if let Some(state) = owner.state().await
                && state.evidence == Evidence::ScreenIdle
            {
                break state;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(baseline.completed, 0);

    let working = format!("{idle}\x1b[21;1H  ◦ Working (2s • esc to interrupt)\x1b[22;3H");
    live.input(working.as_bytes()).await;
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            if let Some(state) = owner.state().await
                && state.evidence == Evidence::ScreenWorking
            {
                assert_eq!(state.agent_id, baseline.agent_id);
                assert_eq!(state.completed, 0);
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();

    live.input(idle.as_bytes()).await;
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            if let Some(state) = owner.state().await
                && state.evidence == Evidence::ScreenIdle
            {
                assert_eq!(state.agent_id, baseline.agent_id);
                assert_eq!(state.completed, 1);
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    live.finish().await;
}

async fn graph_delivery_destination(live: &Live) -> (Uuid, Uuid, PathBuf) {
    let (launcher, observed) =
        crate::runtime::test_graph_pty::recording_agent(&live.f.path.join("receiver"));
    let result = live
        .hub
        .call(
            live.f.session.clone(),
            Operation::Create {
                cwd: live.f.path.to_str().unwrap().into(),
                shell: launcher.to_str().unwrap().into(),
            },
        )
        .await
        .unwrap();
    let pane = serde_json::from_value(result["pane_id"].clone()).unwrap();
    let status = live
        .hub
        .call(live.f.session.clone(), Operation::Status(pane))
        .await
        .unwrap();
    let run = serde_json::from_value(status["run_id"].clone()).unwrap();
    (pane, run, observed)
}

async fn wait_graph_evidence(
    live: &Live,
    pane: Uuid,
    evidence: sodashitsu_agent_observation::Evidence,
) {
    let owner = live.hub.graph_owner_for_test(pane).await.unwrap();
    tokio::time::timeout(Duration::from_secs(6), async {
        loop {
            if owner
                .state()
                .await
                .is_some_and(|state| state.evidence == evidence)
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
}

async fn graph_deliver_completion(live: &Live, to: Uuid) {
    use sodashitsu_agent_observation::Evidence;
    let idle = "\x1b[2J\x1b[22;1H› \x1b[23;1H  ? for shortcuts\x1b[22;3H";
    live.input(idle.as_bytes()).await;
    wait_graph_evidence(live, live.f.pane, Evidence::ScreenIdle).await;
    wait_graph_evidence(live, to, Evidence::ScreenIdle).await;
    let working = format!("{idle}\x1b[21;1H  ◦ Working (2s • esc to interrupt)\x1b[22;3H");
    live.input(working.as_bytes()).await;
    wait_graph_evidence(live, live.f.pane, Evidence::ScreenWorking).await;
    live.input(idle.as_bytes()).await;
}

async fn received_prefix(path: &std::path::Path, prefix: &[u8]) {
    tokio::time::timeout(Duration::from_secs(7), async {
        loop {
            let bytes = fs::read(path).unwrap_or_default();
            if bytes.starts_with(prefix) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
}

async fn wait_for_graph_history(live: &Live) -> Vec<serde_json::Value> {
    tokio::time::timeout(Duration::from_secs(4), async {
        loop {
            let grant = live.client.grant(&live.f.auth).unwrap();
            let runs = live.hub.graph_history(grant, None, 10).await.unwrap();
            if !runs.is_empty() {
                return runs
                    .iter()
                    .map(|run| serde_json::to_value(run.as_ref()).unwrap())
                    .collect();
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap()
}

fn assert_single_graph_failure(runs: &[serde_json::Value], reason: &str) {
    assert_eq!(runs.len(), 1, "{runs:?}");
    assert_eq!(runs[0]["result"], "failed");
    assert_eq!(runs[0]["reason"], reason);
    assert!(runs[0].get("text").is_none());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn graph_completion_writes_body_then_enter_once_using_the_final_durable_slot() {
    let live = Live::mode(true, true).await;
    let (to, _, recorded) = graph_delivery_destination(&live).await;
    owner_graph_patch(&live, 0, vec![serde_json::json!({
        "op":"add","from":live.f.pane,"to":to,"limit":1,
        "rule":{"kind":"trigger","on":"done","prompt":"follow-up","output_lines":null,"when_busy":"wait"},
    })]).await;
    graph_deliver_completion(&live, to).await;
    let body = b"\x1b[200~follow-up\x1b[201~";
    received_prefix(&recorded, body).await;
    assert_eq!(fs::read(&recorded).unwrap(), body);
    tokio::time::sleep(Duration::from_millis(850)).await;
    assert_eq!(fs::read(&recorded).unwrap(), body);
    let all = [body.as_slice(), b"\r"].concat();
    received_prefix(&recorded, &all).await;
    assert_eq!(fs::read(&recorded).unwrap(), all);

    let saved = fs::read(live.f.path.join("state/graph-links.json")).unwrap();
    let document = sodashitsu_domain::graph_links::Document::parse(&saved).unwrap();
    let panes = [live.f.pane, to].into();
    let view = document.view(&panes);
    let link = view.triggers().next().unwrap();
    assert_eq!(link.used_slots(), 1);
    assert!(!link.enables_delivery());
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(fs::read(&recorded).unwrap(), all);
    live.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn graph_completion_stops_before_enter_when_manual_input_wins() {
    let live = Live::mode(true, true).await;
    let (to, to_run, recorded) = graph_delivery_destination(&live).await;
    owner_graph_patch(&live, 0, vec![serde_json::json!({
        "op":"add","from":live.f.pane,"to":to,"limit":1,
        "rule":{"kind":"trigger","on":"done","prompt":"no-auto-submit","output_lines":null,"when_busy":"wait"},
    })]).await;
    graph_deliver_completion(&live, to).await;
    let body = b"\x1b[200~no-auto-submit\x1b[201~";
    received_prefix(&recorded, body).await;
    let grant = live.client.grant(&live.f.auth).unwrap();
    let result = live
        .hub
        .call(
            live.f.session.clone(),
            Operation::Input(to, to_run, grant, b"manual".to_vec()),
        )
        .await
        .unwrap();
    assert_eq!(result["accepted_bytes"], 6);
    let expected = [body.as_slice(), b"manual"].concat();
    received_prefix(&recorded, &expected).await;
    tokio::time::sleep(Duration::from_millis(1250)).await;
    assert_eq!(fs::read(&recorded).unwrap(), expected);
    assert_single_graph_failure(&wait_for_graph_history(&live).await, "partial");
    let saved = fs::read(live.f.path.join("state/graph-links.json")).unwrap();
    let document = sodashitsu_domain::graph_links::Document::parse(&saved).unwrap();
    let panes = [live.f.pane, to].into();
    assert_eq!(
        document
            .view(&panes)
            .triggers()
            .next()
            .unwrap()
            .used_slots(),
        1
    );
    live.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn graph_completion_never_writes_when_its_durable_reservation_cannot_commit() {
    let live = Live::mode(true, true).await;
    let (to, _, recorded) = graph_delivery_destination(&live).await;
    owner_graph_patch(&live, 0, vec![serde_json::json!({
        "op":"add","from":live.f.pane,"to":to,"limit":1,
        "rule":{"kind":"trigger","on":"done","prompt":"no-unreserved-write","output_lines":null,"when_busy":"wait"},
    })]).await;
    let path = live.f.path.join("state/graph-links.json");
    let before = fs::read(&path).unwrap();
    let unrelated_pane = live
        .hub
        .call(
            live.f.session.clone(),
            Operation::Create {
                cwd: live.f.path.to_str().unwrap().into(),
                shell: "/bin/cat".to_owned(),
            },
        )
        .await
        .unwrap();
    let unrelated: Uuid = serde_json::from_value(unrelated_pane["pane_id"].clone()).unwrap();
    let unrelated_status = live
        .hub
        .call(live.f.session.clone(), Operation::Status(unrelated))
        .await
        .unwrap();
    let unrelated_run = serde_json::from_value(unrelated_status["run_id"].clone()).unwrap();
    let (preparing, release) = live.f.files.pause_next_graph_save(true);
    graph_deliver_completion(&live, to).await;
    tokio::time::timeout(Duration::from_secs(6), preparing)
        .await
        .unwrap()
        .unwrap();
    let grant = live.client.grant(&live.f.auth).unwrap();
    let peer = tokio::time::timeout(
        Duration::from_secs(1),
        live.hub.call(
            live.f.session.clone(),
            Operation::Input(unrelated, unrelated_run, grant, b"peer\n".to_vec()),
        ),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(peer["accepted_bytes"], 5);
    assert_eq!(fs::read(&path).unwrap(), before);
    assert!(fs::read(&recorded).unwrap_or_default().is_empty());
    release.send(()).unwrap();
    tokio::time::sleep(Duration::from_millis(1200)).await;
    assert_eq!(fs::read(path).unwrap(), before);
    assert!(fs::read(&recorded).unwrap_or_default().is_empty());
    assert_single_graph_failure(&wait_for_graph_history(&live).await, "reservation_failed");
    live.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn graph_completion_reopening_the_exhausted_line_revokes_an_earlier_submit() {
    let live = Live::mode(true, true).await;
    let (to, _, recorded) = graph_delivery_destination(&live).await;
    owner_graph_patch(&live, 0, vec![serde_json::json!({
        "op":"add","from":live.f.pane,"to":to,"limit":1,
        "rule":{"kind":"trigger","on":"done","prompt":"previous-cycle","output_lines":null,"when_busy":"wait"},
    })]).await;
    let path = live.f.path.join("state/graph-links.json");
    let graph: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let link = graph["links"][0]["id"].clone();
    graph_deliver_completion(&live, to).await;
    let body = b"\x1b[200~previous-cycle\x1b[201~";
    received_prefix(&recorded, body).await;
    owner_graph_patch(
        &live,
        1,
        vec![serde_json::json!({"op":"pause_link","id":link,"paused":false})],
    )
    .await;
    tokio::time::sleep(Duration::from_millis(1250)).await;
    assert_eq!(fs::read(&recorded).unwrap(), body);
    let saved = fs::read(path).unwrap();
    let document = sodashitsu_domain::graph_links::Document::parse(&saved).unwrap();
    let panes = [live.f.pane, to].into();
    let view = document.view(&panes);
    let link = view.triggers().next().unwrap();
    assert_eq!(link.used_slots(), 0);
    assert!(link.enables_delivery());
    live.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn graph_completion_retains_the_slot_on_uncertain_storage_without_retrying() {
    let live = Live::mode(true, true).await;
    let (to, _, recorded) = graph_delivery_destination(&live).await;
    owner_graph_patch(&live, 0, vec![serde_json::json!({
        "op":"add","from":live.f.pane,"to":to,"limit":1,
        "rule":{"kind":"trigger","on":"done","prompt":"unknown-commit","output_lines":null,"when_busy":"wait"},
    })]).await;
    live.f.files.reject_next_graph_save(true);
    graph_deliver_completion(&live, to).await;
    let owner = live.hub.graph_owner_for_test(live.f.pane).await.unwrap();
    tokio::time::timeout(Duration::from_secs(6), async {
        while owner.selection().1 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    let view = live
        .hub
        .graph_settings(
            live.client.grant(&live.f.auth).unwrap(),
            GraphSettingsRequest::Links,
        )
        .await
        .unwrap();
    assert_eq!(view["links"][0]["paused"], true);
    tokio::time::sleep(Duration::from_millis(1250)).await;
    assert!(fs::read(&recorded).unwrap().is_empty());
    live.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn graph_completion_does_not_submit_into_a_replacement_run() {
    let live = Live::mode(true, true).await;
    let (to, original, recorded) = graph_delivery_destination(&live).await;
    owner_graph_patch(&live, 0, vec![serde_json::json!({
        "op":"add","from":live.f.pane,"to":to,"limit":1,
        "rule":{"kind":"trigger","on":"done","prompt":"old-recipient","output_lines":null,"when_busy":"wait"},
    })]).await;
    graph_deliver_completion(&live, to).await;
    let body = b"\x1b[200~old-recipient\x1b[201~";
    received_prefix(&recorded, body).await;
    let grant = live.client.grant(&live.f.auth).unwrap();
    live.hub
        .call(live.f.session.clone(), Operation::Stop(to, original, grant))
        .await
        .unwrap();
    assert_eq!(fs::read(&recorded).unwrap(), body);
    live.hub
        .call(live.f.session.clone(), Operation::Start(to))
        .await
        .unwrap();
    let new = live.hub.graph_owner_for_test(to).await.unwrap();
    assert_ne!(new.run, original);
    tokio::time::sleep(Duration::from_millis(1350)).await;
    assert!(fs::read(&recorded).unwrap().is_empty());
    live.finish().await;
}

async fn approval_fixture() -> (Live, Uuid, PathBuf) {
    use crate::runtime::test_graph_pty::CODEX_IDLE;
    use sodashitsu_agent_observation::Evidence;

    let live = Live::mode(true, true).await;
    let (to, _, recorded) = graph_delivery_destination(&live).await;
    owner_graph_patch(
        &live,
        0,
        vec![serde_json::json!({
            "op":"add","from":live.f.pane,"to":to,"limit":1,
            "rule":{"kind":"trigger","on":"blocked","prompt":"approval follow-up","output_lines":null,"when_busy":"wait"},
        })],
    )
    .await;
    live.input(CODEX_IDLE.as_bytes()).await;
    wait_graph_evidence(&live, live.f.pane, Evidence::ScreenIdle).await;
    wait_graph_evidence(&live, to, Evidence::ScreenIdle).await;
    (live, to, recorded)
}

async fn approval_source_marker(live: &Live, screen: &str) {
    let marked = format!("{screen}\x1b[18;1Happroval source changed\x1b[22;3H");
    live.input(marked.as_bytes()).await;
    tokio::time::timeout(Duration::from_millis(800), async {
        loop {
            let snapshot = live
                .hub
                .call(live.f.session.clone(), Operation::Info(live.f.pane))
                .await
                .unwrap();
            if snapshot["terminal"]["screen"]
                .as_array()
                .unwrap()
                .iter()
                .any(|line| {
                    line.as_str()
                        .is_some_and(|line| line.contains("approval source changed"))
                })
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("source update must reach the terminal before the next physical write");
}

fn approval_slots(live: &Live, to: Uuid) -> u64 {
    let saved = fs::read(live.f.path.join("state/graph-links.json")).unwrap();
    let document = sodashitsu_domain::graph_links::Document::parse(&saved).unwrap();
    let panes = [live.f.pane, to].into();
    document
        .view(&panes)
        .triggers()
        .next()
        .unwrap()
        .used_slots()
}

async fn assert_approval_settled(
    live: &Live,
    recorded: &std::path::Path,
    bytes: &[u8],
    reason: &str,
) {
    let runs = wait_for_graph_history(live).await;
    assert_single_graph_failure(&runs, reason);
    tokio::time::sleep(Duration::from_millis(1100)).await;
    assert_eq!(fs::read(recorded).unwrap_or_default(), bytes);
    assert_eq!(wait_for_graph_history(live).await, runs);
}

fn approval_limit_receiver(
    live: &Live,
) -> tokio::sync::broadcast::Receiver<crate::runtime::panes::LimitEvent> {
    let grant = live.client.grant(&live.f.auth).unwrap();
    live.hub.subscribe_graph_limits(&grant).unwrap()
}

async fn assert_approval_limit(
    live: &Live,
    subscribed: &mut tokio::sync::broadcast::Receiver<crate::runtime::panes::LimitEvent>,
    expected: bool,
) {
    if expected {
        let notice = tokio::time::timeout(Duration::from_secs(2), subscribed.recv())
            .await
            .unwrap()
            .unwrap();
        let runs = wait_for_graph_history(live).await;
        assert_eq!(runs[0]["link_id"], notice.link_id.to_string());
        assert_eq!(notice.limit, 1);
        assert!(notice.current.while_open(|| ()).is_some());
    }
    assert!(
        tokio::time::timeout(Duration::from_millis(260), subscribed.recv())
            .await
            .is_err(),
        "unexpected additional cap notice"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn graph_approval_resolution_before_body_refunds_the_reservation() {
    use crate::runtime::test_graph_pty::{CODEX_APPROVAL, CODEX_IDLE};

    let (live, to, recorded) = approval_fixture().await;
    let mut subscribed = approval_limit_receiver(&live);
    let (saving, release) = live.f.files.pause_next_graph_save(false);
    live.input(CODEX_APPROVAL.as_bytes()).await;
    tokio::time::timeout(Duration::from_secs(6), saving)
        .await
        .unwrap()
        .unwrap();
    approval_source_marker(&live, CODEX_IDLE).await;
    assert!(fs::read(&recorded).unwrap_or_default().is_empty());
    release.send(()).unwrap();
    assert_approval_settled(&live, &recorded, b"", "unwritten").await;
    assert_eq!(approval_slots(&live, to), 0);
    assert_approval_limit(&live, &mut subscribed, false).await;
    live.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn graph_approval_resolution_after_body_revokes_enter_and_keeps_the_reservation() {
    use crate::runtime::test_graph_pty::{CODEX_APPROVAL, CODEX_IDLE};

    let (live, to, recorded) = approval_fixture().await;
    let mut subscribed = approval_limit_receiver(&live);
    live.input(CODEX_APPROVAL.as_bytes()).await;
    let body = b"\x1b[200~approval follow-up\x1b[201~";
    received_prefix(&recorded, body).await;
    approval_source_marker(&live, CODEX_IDLE).await;
    assert_approval_settled(&live, &recorded, body, "partial").await;
    assert_eq!(approval_slots(&live, to), 1);
    assert_approval_limit(&live, &mut subscribed, true).await;
    live.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn graph_approval_repaint_in_the_same_round_refunds_an_unwritten_body() {
    use crate::runtime::test_graph_pty::CODEX_APPROVAL;

    let (live, to, recorded) = approval_fixture().await;
    let (saving, release) = live.f.files.pause_next_graph_save(false);
    live.input(CODEX_APPROVAL.as_bytes()).await;
    tokio::time::timeout(Duration::from_secs(6), saving)
        .await
        .unwrap()
        .unwrap();
    approval_source_marker(&live, CODEX_APPROVAL).await;
    release.send(()).unwrap();
    assert_approval_settled(&live, &recorded, b"", "unwritten").await;
    assert_eq!(approval_slots(&live, to), 0);
    live.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn graph_approval_missing_write_receipt_keeps_the_reservation_without_replay() {
    use crate::runtime::test_graph_pty::CODEX_APPROVAL;

    let (live, to, recorded) = approval_fixture().await;
    let mut subscribed = approval_limit_receiver(&live);
    live.hub
        .graph_owner_for_test(to)
        .await
        .unwrap()
        .omit_next_graph_receipt();
    live.input(CODEX_APPROVAL.as_bytes()).await;
    let bytes = b"\x1b[200~approval follow-up\x1b[201~\r";
    received_prefix(&recorded, bytes).await;
    assert_approval_settled(&live, &recorded, bytes, "write_unknown").await;
    assert_eq!(approval_slots(&live, to), 1);
    assert_approval_limit(&live, &mut subscribed, true).await;
    live.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn graph_approval_replacement_cannot_use_the_old_source_after_body() {
    use crate::runtime::test_graph_pty::CODEX_APPROVAL;

    let (live, to, recorded) = approval_fixture().await;
    live.input(CODEX_APPROVAL.as_bytes()).await;
    let body = b"\x1b[200~approval follow-up\x1b[201~";
    received_prefix(&recorded, body).await;
    live.hub
        .call(
            live.f.session.clone(),
            Operation::Stop(
                live.f.pane,
                live.run,
                live.client.grant(&live.f.auth).unwrap(),
            ),
        )
        .await
        .unwrap();
    live.hub
        .call(live.f.session.clone(), Operation::Start(live.f.pane))
        .await
        .unwrap();
    let source = live.hub.graph_owner_for_test(live.f.pane).await.unwrap();
    assert_ne!(source.run, live.run);
    assert_approval_settled(&live, &recorded, body, "partial").await;
    assert_eq!(approval_slots(&live, to), 1);
    live.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn graph_approval_waiting_for_a_working_target_is_cancelled_by_source_resolution() {
    use crate::runtime::test_graph_pty::{CODEX_IDLE, drawable_agent, recording_key_agent};
    use sodashitsu_agent_observation::Evidence;

    let fixture = Fixture::new().await;
    let (launcher, _recorded, approval) =
        recording_key_agent(&fixture.path.join("approval-source"));
    let live = Live::launch(fixture, launcher).await;
    let program = drawable_agent(&live.f.path.join("working-receiver"));
    let pane = live
        .hub
        .call(
            live.f.session.clone(),
            Operation::Create {
                cwd: live.f.path.to_str().unwrap().into(),
                shell: program.to_str().unwrap().into(),
            },
        )
        .await
        .unwrap();
    let to = serde_json::from_value(pane["pane_id"].clone()).unwrap();
    let owner = live.hub.graph_owner_for_test(to).await.unwrap();
    let set_target_screen = |screen: &str| {
        let input = Operation::Input(
            to,
            owner.run,
            live.client.grant(&live.f.auth).unwrap(),
            screen.as_bytes().to_vec(),
        );
        live.hub.call(live.f.session.clone(), input)
    };
    owner_graph_patch(
        &live,
        0,
        vec![serde_json::json!({
            "op":"add","from":live.f.pane,"to":to,"limit":1,
            "rule":{"kind":"approval","mode":"notify","output_lines":5},
        })],
    )
    .await;
    let working = format!("{CODEX_IDLE}\x1b[21;1H  ◦ Working (2s • esc to interrupt)\x1b[22;3H");
    set_target_screen(&working).await.unwrap();
    wait_graph_evidence(&live, live.f.pane, Evidence::ScreenIdle).await;
    wait_graph_evidence(&live, to, Evidence::ScreenWorking).await;
    fs::write(&approval, b"").unwrap();
    let waiting = wait_for_graph_history(&live).await;
    assert_eq!(waiting.len(), 1, "{waiting:?}");
    assert_eq!(waiting[0]["result"], "waiting");
    assert_eq!(approval_slots(&live, to), 0);

    let repaint = approval.with_file_name("repaint");
    let repainted = approval.with_file_name("repainted");
    fs::write(repaint, b"").unwrap();
    tokio::time::timeout(Duration::from_secs(6), async {
        while !repainted.exists() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    wait_graph_evidence(&live, live.f.pane, Evidence::ScreenIdle).await;
    set_target_screen(CODEX_IDLE).await.unwrap();
    wait_graph_evidence(&live, to, Evidence::ScreenIdle).await;
    tokio::time::sleep(Duration::from_millis(1100)).await;
    let runs = wait_for_graph_history(&live).await;
    assert_eq!(runs.len(), 2, "{runs:?}");
    assert_eq!(runs[0]["result"], "skipped");
    assert_eq!(runs[0]["reason"], "resolved");
    assert_eq!(runs[1], waiting[0]);
    assert_eq!(approval_slots(&live, to), 0);
    live.finish().await;
}

// The PTY still reports its physical write internally; the owner-to-caller
// receipt is deliberately withheld. Unknown describes that lost confirmation.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn first_notice_unknown_receipt_preserves_body_or_body_and_enter_without_replay() {
    use sodashitsu_pty::InputWrite;
    let body = b"\x1b[200~notice body\x1b[201~";
    let complete = b"\x1b[200~notice body\x1b[201~\r";
    for stop_after_body in [true, false] {
        let (live, run, actor, proof, recorded) = first_notice_owner().await;
        let (entered, release) = live
            .hub
            .graph_owner_for_test(live.f.pane)
            .await
            .unwrap()
            .pause_next_graph_receipt(false);
        let initiating = live
            .f
            .clients
            .register(&live.f.auth, live.f.session.clone())
            .unwrap();
        let grant = initiating.grant(&live.f.auth).unwrap();
        let manual_input = run.manual_input_generation();
        let deadline = std::time::Instant::now() + Duration::from_secs(4);
        let writing = tokio::spawn(async move {
            run.fork_notice(
                grant,
                actor,
                proof,
                manual_input,
                Arc::from("notice body"),
                deadline,
            )
            .await
        });
        entered.await.unwrap();
        let expected: &[u8] = if stop_after_body { body } else { complete };
        received_prefix(&recorded, expected).await;
        // For the first case this revokes Enter; for the second both writes
        // are already visible before the connection is closed.
        drop(initiating);
        assert_eq!(writing.await.unwrap(), InputWrite::Unknown);
        release.send(()).unwrap();
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(fs::read(&recorded).unwrap(), expected);
        live.finish().await;
    }
}

#[tokio::test(flavor = "current_thread")]
async fn queued_grid_release_survives_dropped_completion_receiver() {
    use crate::runtime::panes::GridAction;
    let l = Live::new(false).await;
    let baseline = l
        .hub
        .call(l.f.session.clone(), Operation::Info(l.f.pane))
        .await
        .unwrap();
    let id = Uuid::new_v4();
    let acquired = l
        .hub
        .call(
            l.f.session.clone(),
            Operation::Grid(
                l.f.pane,
                l.run,
                l.client.grant(&l.f.auth).unwrap(),
                id,
                GridAction::Acquire(Geometry {
                    cols: 87,
                    rows: 27,
                    ..Geometry::default()
                }),
            ),
        )
        .await
        .unwrap();
    assert_eq!(acquired["status"], "acquired");
    {
        // One poll on a single-thread runtime admits the hub job, then only
        // drops its reply receiver; the queued owner intent must still execute.
        let release = l.hub.call(
            l.f.session.clone(),
            Operation::Grid(
                l.f.pane,
                l.run,
                l.client.grant(&l.f.auth).unwrap(),
                id,
                GridAction::Release,
            ),
        );
        tokio::pin!(release);
        assert!(matches!(
            futures_util::poll!(release.as_mut()),
            std::task::Poll::Pending
        ));
    }
    let observed = l
        .hub
        .call(l.f.session.clone(), Operation::Info(l.f.pane))
        .await
        .unwrap();
    assert_eq!(observed["terminal"]["cols"], baseline["terminal"]["cols"]);
    assert_eq!(observed["terminal"]["rows"], baseline["terminal"]["rows"]);
    let again = l
        .hub
        .call(
            l.f.session.clone(),
            Operation::Grid(
                l.f.pane,
                l.run,
                l.client.grant(&l.f.auth).unwrap(),
                Uuid::new_v4(),
                GridAction::Acquire(Geometry {
                    cols: 88,
                    rows: 28,
                    ..Geometry::default()
                }),
            ),
        )
        .await
        .unwrap();
    assert_eq!(again["status"], "acquired");
    l.finish().await;
}
