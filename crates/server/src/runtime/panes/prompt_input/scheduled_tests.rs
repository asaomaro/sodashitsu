use super::*;
use crate::runtime::{
    agents,
    http::AgentHttpFixture,
    pane_invocation::test_reporter::{PromptReporter, prompt_reporter},
    panes::ReportKind,
    schedules::Store,
};
use serde_json::{Value, json};
use sodashitsu_protocol::agent_report::{CodexTurnActivity, Event, Source as EventSource, TurnId};
use sodashitsu_pty::InputWrite;
use sodashitsu_schedules::{Action, Draft, Id as ScheduleId, StartMode, Trigger, UtcMillis};
use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf, time::Duration};

const WAIT: Duration = Duration::from_secs(7);

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn completion_retries_when_owner_is_already_observing() {
    use sodashitsu_protocol::pane_invocation::{Capability, Operation, Reply, Request};
    let fixture = Fixture::new().await;
    fixture.show_composer().await;
    let shared = &fixture.http.server.shared;
    let context = shared.agents.clone();
    let initial_reads = context.physical_reads_for_test();
    let session = SessionId::parse("completion-owner-busy").unwrap();
    let send_physical = |event| {
        let mut request = Request::status(
            fixture.reporter.target,
            Capability::new(*fixture.reporter.capability.bytes()),
        );
        request.operation = Operation::AgentReport(event);
        fs::write(fixture.directory.join("report-pending"), request.encode()).unwrap();
        fs::rename(
            fixture.directory.join("report-pending"),
            fixture.directory.join("report-request"),
        )
        .unwrap();
    };
    let response = || async {
        let path = fixture.directory.join("report-response");
        until(|| path.exists()).await;
        let reply = Reply::parse(&fs::read(&path).unwrap()).unwrap();
        fs::remove_file(path).unwrap();
        assert_eq!(reply, Reply::ReportAccepted(fixture.reporter.target));
    };
    send_physical(Event::Start {
        engine: Engine::Codex,
        session: session.clone(),
        source: EventSource::Startup,
    });
    response().await;
    let request =
        sodashitsu_agent_observation::Request::new(fixture.workspace, fixture.pane, fixture.run)
            .unwrap();
    let caller = context.caller(fixture.http.secret()).unwrap();
    let admission = context
        .admit(context.bind(caller, request).unwrap())
        .unwrap();
    let (gate, release) = context.pause_next_read_for_test();
    let panes = shared.panes.clone();
    let first = tokio::spawn(async move { panes.observe_agent(admission).await });
    gate.entered().await;
    for activity in [CodexTurnActivity::Submitted, CodexTurnActivity::Stopped] {
        send_physical(Event::CodexTurn {
            session: session.clone(),
            turn: TurnId::parse("owner-busy").unwrap(),
            activity,
        });
        response().await;
    }
    let stop_accepted = Instant::now();
    tokio::time::sleep(Duration::from_millis(650)).await;
    assert!(
        !fixture
            .panes()
            .completion_ready_for_test(fixture.pane)
            .await
    );
    release.send(()).unwrap();
    let _ = first.await.unwrap();
    tokio::time::timeout(Duration::from_millis(650), async {
        while !fixture
            .panes()
            .completion_ready_for_test(fixture.pane)
            .await
        {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    assert!(stop_accepted.elapsed() < Duration::from_millis(1500));
    assert!(context.physical_reads_for_test() > initial_reads);
    fixture.http.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn completion_busy_retries_after_real_slots_release_before_original_deadline() {
    use sodashitsu_protocol::pane_invocation::{Capability, Operation, Reply, Request};

    let fixture = Fixture::new().await;
    fixture.show_composer().await;
    let shared = &fixture.http.server.shared;
    let context = shared.agents.clone();
    let initial_reads = context.physical_reads_for_test();
    let session = SessionId::parse("completion-admission-busy").unwrap();
    let send_physical = |event| {
        let mut request = Request::status(
            fixture.reporter.target,
            Capability::new(*fixture.reporter.capability.bytes()),
        );
        request.operation = Operation::AgentReport(event);
        fs::write(fixture.directory.join("report-pending"), request.encode()).unwrap();
        fs::rename(
            fixture.directory.join("report-pending"),
            fixture.directory.join("report-request"),
        )
        .unwrap();
    };
    let response = || async {
        let path = fixture.directory.join("report-response");
        until(|| path.exists()).await;
        let reply = Reply::parse(&fs::read(&path).unwrap()).unwrap();
        fs::remove_file(path).unwrap();
        assert_eq!(reply, Reply::ReportAccepted(fixture.reporter.target));
    };
    send_physical(Event::Start {
        engine: Engine::Codex,
        session: session.clone(),
        source: EventSource::Startup,
    });
    response().await;
    let request =
        sodashitsu_agent_observation::Request::new(fixture.workspace, fixture.pane, fixture.run)
            .unwrap();
    let caller = context.caller(fixture.http.secret()).unwrap();
    let a = context
        .admit(context.bind(caller.clone(), request).unwrap())
        .unwrap();
    let b = context
        .admit(context.bind(caller, request).unwrap())
        .unwrap();
    for activity in [CodexTurnActivity::Submitted, CodexTurnActivity::Stopped] {
        send_physical(Event::CodexTurn {
            session: session.clone(),
            turn: TurnId::parse("busy").unwrap(),
            activity,
        });
        response().await;
    }
    let stop_accepted = Instant::now();
    tokio::time::sleep(Duration::from_millis(650)).await;
    assert_eq!(context.physical_reads_for_test(), initial_reads);
    // A due Busy retry must not spin and starve the Hub's normal control queue.
    let candidate = tokio::time::timeout(
        Duration::from_millis(150),
        fixture.panes().completion_candidate_for_test(fixture.pane),
    )
    .await
    .unwrap();
    assert_eq!(candidate, Some(true));
    drop(a);
    drop(b);
    tokio::time::timeout(Duration::from_millis(650), async {
        while !fixture
            .panes()
            .completion_ready_for_test(fixture.pane)
            .await
        {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    // The test succeeds before the original 1500 ms proof window could expire.
    assert!(stop_accepted.elapsed() < Duration::from_millis(1500));
    assert_eq!(context.physical_reads_for_test(), initial_reads + 1);
    fixture.http.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn notification_reply_rejects_changed_screen_before_first_byte() {
    for mode in [0, 1, 2, 3, 4, 5] {
        notification_reply_changed_screen_case(mode).await;
    }
}

async fn notification_reply_changed_screen_case(mode: u8) {
    use crate::runtime::panes::{NoticeSummaryAuthority, NotificationRequest, ReplyAdmission};
    use sodashitsu_protocol::{
        notifications::{Target, reply},
        pane_invocation::{Capability, Operation, Reply, Request},
    };
    use std::sync::Arc;

    let fixture = Fixture::new().await;
    fixture.show_composer().await;
    fixture.enable_bracketed_paste().await;
    let session = SessionId::parse("physical-notification-test").unwrap();
    for event in [
        Event::Start {
            engine: Engine::Codex,
            session: session.clone(),
            source: EventSource::Startup,
        },
        Event::CodexTurn {
            session: session.clone(),
            turn: TurnId::parse("turn").unwrap(),
            activity: CodexTurnActivity::Submitted,
        },
        Event::CodexTurn {
            session: session.clone(),
            turn: TurnId::parse("turn").unwrap(),
            activity: CodexTurnActivity::Stopped,
        },
    ] {
        let mut request = Request::status(
            fixture.reporter.target,
            Capability::new(*fixture.reporter.capability.bytes()),
        );
        request.operation = Operation::AgentReport(event);
        fs::write(fixture.directory.join("report-pending"), request.encode()).unwrap();
        fs::rename(
            fixture.directory.join("report-pending"),
            fixture.directory.join("report-request"),
        )
        .unwrap();
        let path = fixture.directory.join("report-response");
        until(|| path.exists()).await;
        assert_eq!(
            Reply::parse(&fs::read(&path).unwrap()).unwrap(),
            Reply::ReportAccepted(fixture.reporter.target)
        );
        fs::remove_file(path).unwrap();
    }
    let shared = &fixture.http.server.shared;
    let secret = fixture.http.secret();
    let lease = shared
        .clients
        .register(&shared.auth, secret.clone())
        .unwrap();
    let connection = lease.grant(&shared.auth).unwrap();
    let target = Target {
        workspace_id: fixture.workspace,
        pane_id: fixture.pane,
        run_id: fixture.run,
    };
    let deadline = Instant::now() + WAIT;
    let observed = tokio::time::timeout(WAIT, async {
        loop {
            let result = shared
                .panes
                .notification(NotificationRequest {
                    target,
                    connection: connection.clone(),
                    session: secret.clone(),
                    actor: None,
                    expected: None,
                    deadline,
                    admission: Arc::default(),
                })
                .await;
            if let Ok(observed) = result
                && observed.notice.is_some()
            {
                break observed;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    let location =
        sodashitsu_agent_observation::Request::new(fixture.workspace, fixture.pane, fixture.run)
            .unwrap();
    let observed_actor = tokio::time::timeout(WAIT, async {
        loop {
            let caller = shared.agents.caller(secret.clone()).unwrap();
            let target = shared
                .agents
                .bind_notice_observation(caller, location)
                .unwrap();
            if let Ok(admission) = shared.agents.admit(target)
                && let Ok(reply) = shared.panes.observe_agent(admission).await
                && reply.agent().is_some()
            {
                break reply;
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
    })
    .await
    .unwrap();
    let actor = observed_actor.agent().unwrap();
    let observed = shared
        .panes
        .notification(NotificationRequest {
            target,
            connection: connection.clone(),
            session: secret.clone(),
            actor: None,
            expected: Some(observed.notice.unwrap().notice_id),
            deadline,
            admission: Arc::default(),
        })
        .await
        .unwrap();
    let old_notice = observed.owner.clone().unwrap();
    let settings = shared.summary_settings.get(&connection).unwrap();
    let (summary, _) = NoticeSummaryAuthority::new(
        &observed,
        target,
        actor.id(),
        actor.kind(),
        shared.notifications.clone(),
        shared.summary_settings.clone(),
        settings.revision,
        &shared.agents,
    )
    .await
    .unwrap();
    let attempt = reply::Target {
        workspace_id: fixture.workspace,
        pane_id: fixture.pane,
        run_id: fixture.run,
        notice_id: observed.notice.unwrap().notice_id,
        agent_id: summary.agent_id(),
        attempt_id: Uuid::new_v4(),
    };
    let owner = fixture
        .panes()
        .graph_owner_for_test(fixture.pane)
        .await
        .unwrap();
    let (ready, release) = owner.pause_next_graph_receipt(false);
    let receipts: Arc<crate::runtime::ws::notifications::reply_receipts::Receipts> = Arc::default();
    let result = shared
        .panes
        .submit_notification_reply(
            observed,
            attempt,
            actor.id(),
            actor.kind(),
            "test reply".into(),
            shared.auth.clone(),
            crate::auth::verifier(&secret),
            shared.notifications.clone(),
            receipts.clone(),
        )
        .await
        .unwrap();
    assert!(matches!(result.await.unwrap(), ReplyAdmission::Accepted));
    tokio::time::timeout(WAIT, ready).await.unwrap().unwrap();
    if mode == 0 {
        fixture.show_blocker().await;
    } else if mode == 1 {
        fixture.redraw_body().await;
    } else if mode >= 3 {
        use sodashitsu_protocol::local_tui::{
            ArrangementScreen, DisplayedRun, TabManagementFocus, TransferDestination,
            TransferReply, TransferRequest, TransferResult,
        };
        let document = shared.panes.source().current().unwrap();
        let ws = document
            .snapshot()
            .workspaces
            .iter()
            .find(|w| w.id == fixture.workspace)
            .unwrap();
        let tab = ws
            .tabs
            .iter()
            .find(|t| t.panes.iter().any(|p| p.id == fixture.pane))
            .unwrap();
        let screen = ArrangementScreen {
            workspace_id: ws.id,
            tab_id: tab.id,
            selected_pane_id: fixture.pane,
            layout_digest: sodashitsu_domain::terminal_layout_digest(
                &tab.layout,
                tab.zoomed_pane_id,
                [fixture.pane],
            )
            .unwrap(),
            visible_runs: vec![DisplayedRun {
                pane_id: fixture.pane,
                run_id: fixture.run,
            }],
            input: Some(DisplayedRun {
                pane_id: fixture.pane,
                run_id: fixture.run,
            }),
            saved_focus: document
                .snapshot()
                .focus
                .as_ref()
                .map(|f| TabManagementFocus {
                    workspace_id: f.workspace_id,
                    tab_id: f.tab_id,
                    pane_id: f.pane_id,
                }),
        };
        let call = async |request| {
            shared
                .panes
                .call(
                    secret.clone(),
                    crate::runtime::panes::Operation::TransferTerminalPane(
                        request,
                        connection.clone(),
                    ),
                )
                .await
                .unwrap()
        };
        let begun: TransferReply =
            serde_json::from_value(call(TransferRequest::Begin { screen }).await).unwrap();
        let TransferReply::Ok {
            result: TransferResult::Begun {
                source, targets, ..
            },
        } = begun
        else {
            panic!("{begun:?}")
        };
        let choice = targets
            .iter()
            .find(|t| t.workspace_id == fixture.workspace)
            .unwrap()
            .choices
            .iter()
            .find(|c| matches!(c.destination, TransferDestination::NewTab { .. }))
            .unwrap();
        let prepared: TransferReply = serde_json::from_value(
            call(TransferRequest::Prepare {
                source,
                destination: choice.destination.clone(),
                choice_digest: choice.digest,
            })
            .await,
        )
        .unwrap();
        let TransferReply::Ok {
            result: TransferResult::Prepared { plan },
        } = prepared
        else {
            panic!("{prepared:?}")
        };
        if mode == 3 {
            let applied: TransferReply =
                serde_json::from_value(call(TransferRequest::Apply { plan }).await).unwrap();
            assert!(
                matches!(
                    applied,
                    TransferReply::Ok {
                        result: TransferResult::Applied { .. }
                    }
                ),
                "{applied:?}"
            );
            let moved = shared
                .panes
                .notification(NotificationRequest {
                    target,
                    connection: connection.clone(),
                    session: secret.clone(),
                    actor: None,
                    expected: None,
                    deadline: Instant::now() + WAIT,
                    admission: Arc::default(),
                })
                .await
                .unwrap();
            assert_ne!(
                moved
                    .notice
                    .expect("completion projects to moved pane")
                    .notice_id,
                attempt.notice_id
            );
        } else {
            let changes = shared.panes.notice_changes(fixture.workspace);
            let generation = changes.current();
            let (ready_save, release_save) = if mode == 4 {
                shared.files.pause_next_domain_save()
            } else {
                shared.files.pause_next_domain_prepared()
            };
            let (publish_entered, publish_release) = shared.files.pause_next_domain_publication();
            let panes = shared.panes.clone();
            let saved_secret = secret.clone();
            let saved_connection = connection.clone();
            let apply = tokio::spawn(async move {
                panes
                    .call(
                        saved_secret,
                        crate::runtime::panes::Operation::TransferTerminalPane(
                            TransferRequest::Apply { plan },
                            saved_connection,
                        ),
                    )
                    .await
            });
            tokio::time::timeout(WAIT, ready_save)
                .await
                .unwrap()
                .unwrap();
            assert!(old_notice.current().is_some());
            assert!(generation.while_open(|| ()).is_some());
            if mode == 4 {
                let mut conflicting = document.snapshot().clone();
                conflicting.saved_ms += 1;
                let conflicting = sodashitsu_domain::SessionDocument::new(conflicting).unwrap();
                fs::write(
                    fixture.http.config.state_dir.join("session.json"),
                    conflicting.to_json().unwrap(),
                )
                .unwrap();
            } else {
                let temporary = fs::read_dir(&fixture.http.config.state_dir)
                    .unwrap()
                    .map(|e| e.unwrap().path())
                    .find(|p| {
                        p.file_name()
                            .unwrap()
                            .to_str()
                            .unwrap()
                            .starts_with(".soda-tmp-")
                    })
                    .unwrap();
                fs::write(temporary.join("foreign"), b"fixture").unwrap();
            }
            release_save.send(()).unwrap();
            tokio::time::timeout(WAIT, publish_entered)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(*shared.panes.source().current().unwrap(), *document);
            // Test the notice's live gate directly: a global fault can retire the
            // physical completion proof independently of transfer cutover.
            assert!(old_notice.live_gate().while_open(|| ()).is_some());
            assert!(generation.while_open(|| ()).is_some());
            publish_release.send(()).unwrap();
            let _ = tokio::time::timeout(WAIT, apply).await.unwrap().unwrap();
            assert_eq!(
                shared.clients.status(),
                crate::runtime::lifecycle::Status::Fault
            );
            if mode == 4 {
                assert_eq!(*shared.panes.source().current().unwrap(), *document);
            } else {
                assert!(old_notice.live_gate().while_open(|| ()).is_none());
                assert!(generation.while_open(|| ()).is_none());
                assert_ne!(*shared.panes.source().current().unwrap(), *document);
            }
        }
    }
    if mode >= 4 {
        let _ = release.send(());
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(
            fs::read(fixture.directory.join("received"))
                .unwrap()
                .is_empty()
        );
        drop(lease);
        let root = fixture.http.root.clone();
        assert!(matches!(
            fixture.http.server.shutdown().await,
            Err(crate::runtime::Error::Persistence)
        ));
        fs::remove_dir_all(root).unwrap();
        return;
    }
    release.send(()).unwrap();
    tokio::time::timeout(WAIT, async {
        loop {
            if receipts
                .read(crate::auth::verifier(&secret), attempt)
                .is_some_and(|r| {
                    if mode == 2 {
                        matches!(r.state, reply::State::Written)
                    } else {
                        matches!(r.state, reply::State::Unwritten)
                    }
                })
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    let received = fs::read(fixture.directory.join("received")).unwrap();
    if mode == 2 {
        assert_eq!(received, b"\x1b[200~test reply\x1b[201~\r");
    } else {
        assert!(received.is_empty(), "mode {mode}: {received:?}");
    }
    drop(lease);
    fixture.http.finish().await;
}

#[tokio::test]
async fn unproven_turn_is_accepted_without_creating_a_completion_candidate() {
    use sodashitsu_protocol::pane_invocation::{Failure, Operation, Reply};
    let fixture = Fixture::new().await;
    let session = SessionId::parse("unproven-session").unwrap();
    fixture.waiting(&session, "turn", true).await;
    assert_eq!(
        fixture
            .panes()
            .completion_candidate_for_test(fixture.pane)
            .await,
        None
    );
    let stale_turn = Event::CodexTurn {
        session: session.clone(),
        turn: TurnId::parse("old").unwrap(),
        activity: CodexTurnActivity::Stopped,
    };
    assert_eq!(
        fixture
            .reporter
            .invoke(Operation::AgentReport(stale_turn))
            .await,
        Reply::Rejected(Failure::StalePane)
    );
    let old_reporter = PromptReporter {
        socket: fixture.reporter.socket.clone(),
        target: sodashitsu_protocol::pane_invocation::Target {
            pane_id: fixture.pane,
            run_id: Uuid::new_v4(),
        },
        capability: sodashitsu_protocol::pane_invocation::Capability::new(
            *fixture.reporter.capability.bytes(),
        ),
    };
    let event = Event::CodexTurn {
        session,
        turn: TurnId::parse("turn").unwrap(),
        activity: CodexTurnActivity::Continued,
    };
    assert_eq!(
        old_reporter.invoke(Operation::AgentReport(event)).await,
        Reply::Rejected(Failure::StalePane)
    );
    assert_eq!(
        fixture
            .panes()
            .completion_candidate_for_test(fixture.pane)
            .await,
        None
    );
    fixture.http.finish().await;
}

#[tokio::test]
async fn physical_foreground_reports_create_candidate_and_unproven_continuation_cancels_it() {
    use sodashitsu_protocol::pane_invocation::{Capability, Operation, Reply, Request};
    let fixture = Fixture::new().await;
    let context = fixture.panes().agent_context();
    let initial_reads = context.physical_reads_for_test();
    let session = SessionId::parse("physical-session").unwrap();
    let send_physical = |event| {
        let mut request = Request::status(
            fixture.reporter.target,
            Capability::new(*fixture.reporter.capability.bytes()),
        );
        request.operation = Operation::AgentReport(event);
        fs::write(fixture.directory.join("report-pending"), request.encode()).unwrap();
        fs::rename(
            fixture.directory.join("report-pending"),
            fixture.directory.join("report-request"),
        )
        .unwrap();
    };
    let response = || async {
        let path = fixture.directory.join("report-response");
        until(|| path.exists()).await;
        let reply = Reply::parse(&fs::read(&path).unwrap()).unwrap();
        fs::remove_file(path).unwrap();
        assert_eq!(reply, Reply::ReportAccepted(fixture.reporter.target));
    };
    send_physical(Event::Start {
        engine: Engine::Codex,
        session: session.clone(),
        source: EventSource::Startup,
    });
    response().await;
    send_physical(Event::CodexTurn {
        session: session.clone(),
        turn: TurnId::parse("turn").unwrap(),
        activity: CodexTurnActivity::Submitted,
    });
    response().await;
    assert_eq!(
        fixture
            .panes()
            .completion_candidate_for_test(fixture.pane)
            .await,
        Some(false)
    );
    send_physical(Event::CodexTurn {
        session: session.clone(),
        turn: TurnId::parse("turn").unwrap(),
        activity: CodexTurnActivity::Stopped,
    });
    response().await;
    assert_eq!(
        fixture
            .panes()
            .completion_candidate_for_test(fixture.pane)
            .await,
        Some(true)
    );
    fixture
        .report(&session, "turn", CodexTurnActivity::Continued)
        .await;
    assert_eq!(
        fixture
            .panes()
            .completion_candidate_for_test(fixture.pane)
            .await,
        None
    );
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert_eq!(context.physical_reads_for_test(), initial_reads);
    fixture.show_composer().await;
    for activity in [CodexTurnActivity::Submitted, CodexTurnActivity::Stopped] {
        send_physical(Event::CodexTurn {
            session: session.clone(),
            turn: TurnId::parse("next").unwrap(),
            activity,
        });
        response().await;
    }
    assert_eq!(
        fixture
            .panes()
            .completion_candidate_for_test(fixture.pane)
            .await,
        Some(true)
    );
    tokio::time::timeout(WAIT, async {
        while !fixture
            .panes()
            .completion_ready_for_test(fixture.pane)
            .await
        {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(context.physical_reads_for_test(), initial_reads + 1);
    tokio::time::sleep(Duration::from_millis(1100)).await;
    assert_eq!(context.physical_reads_for_test(), initial_reads + 1);
    assert!(
        fixture
            .panes()
            .completion_ready_for_test(fixture.pane)
            .await
    );
    let shared = &fixture.http.server.shared;
    let secret = fixture.http.secret();
    let lease = shared
        .clients
        .register(&shared.auth, secret.clone())
        .unwrap();
    let grant = lease.grant(&shared.auth).unwrap();
    let target = sodashitsu_protocol::notifications::Target {
        workspace_id: fixture.workspace,
        pane_id: fixture.pane,
        run_id: fixture.run,
    };
    let request = |expected| crate::runtime::panes::NotificationRequest {
        target,
        connection: grant.clone(),
        session: secret.clone(),
        actor: None,
        expected,
        deadline: Instant::now() + WAIT,
        admission: Arc::default(),
    };
    let observed = shared.panes.notification(request(None)).await.unwrap();
    let notice = observed.notice.unwrap();
    assert_eq!(
        notice.kind,
        sodashitsu_protocol::notifications::Kind::Completed
    );
    assert!(notice.occurred_at.is_some());
    assert!(observed.publish(|| ()).is_ok());

    let observed = shared
        .panes
        .notification(request(Some(notice.notice_id)))
        .await
        .unwrap();
    assert!(observed.publish(|| ()).is_ok());
    tokio::time::sleep(sodashitsu_pty::INPUT_PROOF_FRESHNESS + Duration::from_millis(20)).await;
    assert!(observed.publish(|| ()).is_err());
    let observed = shared
        .panes
        .notification(request(Some(notice.notice_id)))
        .await
        .unwrap();
    assert!(observed.publish(|| ()).is_ok());
    let (admitted, resume) = shared
        .notifications
        .pause(crate::runtime::notifications::Point::AfterAdmission);
    let decision = sodashitsu_protocol::notifications::Decision {
        target,
        notice_id: notice.notice_id,
        status: sodashitsu_protocol::notifications::Status::Resolved,
    };
    let receipt = shared
        .notifications
        .update(request(Some(notice.notice_id)), decision)
        .unwrap();
    admitted.await.unwrap();
    shared
        .panes
        .call(
            secret.clone(),
            crate::runtime::panes::Operation::Input(
                fixture.pane,
                fixture.run,
                grant.clone(),
                vec![b'x'],
            ),
        )
        .await
        .unwrap();
    resume.send(()).unwrap();
    assert!(receipt.await.unwrap().is_err());
    assert!(
        shared
            .notifications
            .snapshot()
            .state(crate::runtime::agents::now().unwrap())["notices"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert!(observed.publish(|| ()).is_err());
    assert!(
        shared
            .panes
            .notification(request(Some(notice.notice_id)))
            .await
            .is_err()
    );
    assert_eq!(
        fixture
            .panes()
            .completion_candidate_for_test(fixture.pane)
            .await,
        None
    );
    drop(lease);
    let (gate, release) = context.pause_next_read_for_test();
    for activity in [CodexTurnActivity::Submitted, CodexTurnActivity::Stopped] {
        send_physical(Event::CodexTurn {
            session: session.clone(),
            turn: TurnId::parse("held").unwrap(),
            activity,
        });
        response().await;
    }
    gate.entered().await;
    fixture
        .report(&session, "held", CodexTurnActivity::Continued)
        .await;
    release.send(()).unwrap();
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert!(
        !fixture
            .panes()
            .completion_ready_for_test(fixture.pane)
            .await
    );
    assert_eq!(context.physical_reads_for_test(), initial_reads + 1);
    fixture.show_composer().await;
    let delayed = context.pause_completion_adoption_for_test();
    for activity in [CodexTurnActivity::Submitted, CodexTurnActivity::Stopped] {
        send_physical(Event::CodexTurn {
            session: session.clone(),
            turn: TurnId::parse("expired").unwrap(),
            activity,
        });
        response().await;
    }
    delayed.entered().await;
    tokio::time::sleep(sodashitsu_pty::INPUT_PROOF_FRESHNESS + Duration::from_millis(30)).await;
    delayed.release();
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(
        !fixture
            .panes()
            .completion_ready_for_test(fixture.pane)
            .await
    );
    assert_eq!(context.physical_reads_for_test(), initial_reads + 2);
    // Hold a fresh physical completion while its pane changes membership.
    fixture.show_composer().await;
    let delayed = context.pause_completion_adoption_for_test();
    for activity in [CodexTurnActivity::Submitted, CodexTurnActivity::Stopped] {
        send_physical(Event::CodexTurn {
            session: session.clone(),
            turn: TurnId::parse("relocated").unwrap(),
            activity,
        });
        response().await;
    }
    delayed.entered().await;
    {
        use sodashitsu_protocol::local_tui::{
            ArrangementScreen, DisplayedRun, TabManagementFocus, TransferDestination,
            TransferReply, TransferRequest, TransferResult,
        };
        let shared = &fixture.http.server.shared;
        let secret = fixture.http.secret();
        let lease = shared
            .clients
            .register(&shared.auth, secret.clone())
            .unwrap();
        let grant = lease.grant(&shared.auth).unwrap();
        let document = shared.panes.source().current().unwrap();
        let ws = document
            .snapshot()
            .workspaces
            .iter()
            .find(|w| w.id == fixture.workspace)
            .unwrap();
        let tab = ws
            .tabs
            .iter()
            .find(|t| t.panes.iter().any(|p| p.id == fixture.pane))
            .unwrap();
        let screen = ArrangementScreen {
            workspace_id: ws.id,
            tab_id: tab.id,
            selected_pane_id: fixture.pane,
            layout_digest: sodashitsu_domain::terminal_layout_digest(
                &tab.layout,
                tab.zoomed_pane_id,
                [fixture.pane],
            )
            .unwrap(),
            visible_runs: vec![DisplayedRun {
                pane_id: fixture.pane,
                run_id: fixture.run,
            }],
            input: Some(DisplayedRun {
                pane_id: fixture.pane,
                run_id: fixture.run,
            }),
            saved_focus: document
                .snapshot()
                .focus
                .as_ref()
                .map(|f| TabManagementFocus {
                    workspace_id: f.workspace_id,
                    tab_id: f.tab_id,
                    pane_id: f.pane_id,
                }),
        };
        let call = async |request| {
            shared
                .panes
                .call(
                    secret.clone(),
                    crate::runtime::panes::Operation::TransferTerminalPane(request, grant.clone()),
                )
                .await
                .unwrap()
        };
        let begun: TransferReply =
            serde_json::from_value(call(TransferRequest::Begin { screen }).await).unwrap();
        let TransferReply::Ok {
            result: TransferResult::Begun {
                source, targets, ..
            },
        } = begun
        else {
            panic!("{begun:?}")
        };
        let choice = targets
            .iter()
            .find(|t| t.workspace_id == fixture.workspace)
            .unwrap()
            .choices
            .iter()
            .find(|c| matches!(c.destination, TransferDestination::NewTab { .. }))
            .unwrap();
        let prepared: TransferReply = serde_json::from_value(
            call(TransferRequest::Prepare {
                source,
                destination: choice.destination.clone(),
                choice_digest: choice.digest,
            })
            .await,
        )
        .unwrap();
        let TransferReply::Ok {
            result: TransferResult::Prepared { plan },
        } = prepared
        else {
            panic!("{prepared:?}")
        };
        let applied: TransferReply =
            serde_json::from_value(call(TransferRequest::Apply { plan }).await).unwrap();
        assert!(
            matches!(
                applied,
                TransferReply::Ok {
                    result: TransferResult::Applied { .. }
                }
            ),
            "{applied:?}"
        );
        delayed.release();
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(
            !fixture
                .panes()
                .completion_ready_for_test(fixture.pane)
                .await
        );
        drop(lease);
    }
    let (image_gate, image_release) = context.pause_next_image_check_for_test();
    for activity in [CodexTurnActivity::Submitted, CodexTurnActivity::Stopped] {
        send_physical(Event::CodexTurn {
            session: session.clone(),
            turn: TurnId::parse("exec").unwrap(),
            activity,
        });
        response().await;
    }
    image_gate.entered().await;
    fs::write(fixture.directory.join("replace-image"), "").unwrap();
    let pid_file = fixture.directory.join("replace-image-pid");
    until(|| pid_file.exists()).await;
    let pid: u32 = fs::read_to_string(pid_file).unwrap().parse().unwrap();
    until(|| fs::read_link(format!("/proc/{pid}/exe")).is_ok_and(|exe| exe.ends_with("sleep")))
        .await;
    image_release.send(()).unwrap();
    tokio::time::sleep(Duration::from_millis(1200)).await;
    assert!(
        !fixture
            .panes()
            .completion_ready_for_test(fixture.pane)
            .await
    );
    assert_eq!(context.physical_reads_for_test(), initial_reads + 4);
    fixture.http.finish().await;
}

#[tokio::test]
async fn completion_live_survives_unavailable_image_check_with_waiting_peer() {
    use sodashitsu_protocol::pane_invocation::{Capability, Operation, Reply, Request};
    let fixture = Fixture::new().await;
    let context = fixture.panes().agent_context();
    let initial_reads = context.physical_reads_for_test();
    let session = SessionId::parse("physical-session").unwrap();
    let send_physical = |event| {
        let mut request = Request::status(
            fixture.reporter.target,
            Capability::new(*fixture.reporter.capability.bytes()),
        );
        request.operation = Operation::AgentReport(event);
        fs::write(fixture.directory.join("report-pending"), request.encode()).unwrap();
        fs::rename(
            fixture.directory.join("report-pending"),
            fixture.directory.join("report-request"),
        )
        .unwrap();
    };
    let response = || async {
        let path = fixture.directory.join("report-response");
        until(|| path.exists()).await;
        let reply = Reply::parse(&fs::read(&path).unwrap()).unwrap();
        fs::remove_file(path).unwrap();
        assert_eq!(reply, Reply::ReportAccepted(fixture.reporter.target));
    };
    send_physical(Event::Start {
        engine: Engine::Codex,
        session: session.clone(),
        source: EventSource::Startup,
    });
    response().await;
    send_physical(Event::CodexTurn {
        session: session.clone(),
        turn: TurnId::parse("turn").unwrap(),
        activity: CodexTurnActivity::Submitted,
    });
    response().await;
    assert_eq!(
        fixture
            .panes()
            .completion_candidate_for_test(fixture.pane)
            .await,
        Some(false)
    );
    send_physical(Event::CodexTurn {
        session: session.clone(),
        turn: TurnId::parse("turn").unwrap(),
        activity: CodexTurnActivity::Stopped,
    });
    response().await;
    assert_eq!(
        fixture
            .panes()
            .completion_candidate_for_test(fixture.pane)
            .await,
        Some(true)
    );
    fixture
        .report(&session, "turn", CodexTurnActivity::Continued)
        .await;
    assert_eq!(
        fixture
            .panes()
            .completion_candidate_for_test(fixture.pane)
            .await,
        None
    );
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert_eq!(context.physical_reads_for_test(), initial_reads);
    fixture.show_composer().await;
    for activity in [CodexTurnActivity::Submitted, CodexTurnActivity::Stopped] {
        send_physical(Event::CodexTurn {
            session: session.clone(),
            turn: TurnId::parse("next").unwrap(),
            activity,
        });
        response().await;
    }
    assert_eq!(
        fixture
            .panes()
            .completion_candidate_for_test(fixture.pane)
            .await,
        Some(true)
    );
    tokio::time::timeout(WAIT, async {
        while !fixture
            .panes()
            .completion_ready_for_test(fixture.pane)
            .await
        {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(context.physical_reads_for_test(), initial_reads + 1);
    tokio::time::sleep(Duration::from_millis(1100)).await;
    assert_eq!(context.physical_reads_for_test(), initial_reads + 1);
    assert!(
        fixture
            .panes()
            .completion_ready_for_test(fixture.pane)
            .await
    );
    let shared = &fixture.http.server.shared;
    let secret = fixture.http.secret();
    let lease = shared
        .clients
        .register(&shared.auth, secret.clone())
        .unwrap();
    let grant = lease.grant(&shared.auth).unwrap();
    let target = sodashitsu_protocol::notifications::Target {
        workspace_id: fixture.workspace,
        pane_id: fixture.pane,
        run_id: fixture.run,
    };
    let request = |expected| crate::runtime::panes::NotificationRequest {
        target,
        connection: grant.clone(),
        session: secret.clone(),
        actor: None,
        expected,
        deadline: Instant::now() + WAIT,
        admission: Arc::default(),
    };
    let observed = shared.panes.notification(request(None)).await.unwrap();
    let notice = observed.notice.unwrap();
    assert_eq!(
        notice.kind,
        sodashitsu_protocol::notifications::Kind::Completed
    );
    assert!(notice.occurred_at.is_some());
    assert!(observed.publish(|| ()).is_ok());

    // A stalled physical check must not take an unrelated waiting row or
    // the existing completion row off the descriptive live subscription.
    use futures_util::{SinkExt, StreamExt};
    use sodashitsu_protocol::pane_invocation::SplitDirection;
    use tokio_tungstenite::tungstenite::{Message, client::IntoClientRequest};
    let Reply::Split(child) = fixture
        .reporter
        .invoke(Operation::Split {
            direction: SplitDirection::Right,
            session: secret.expose().to_owned(),
        })
        .await
    else {
        panic!("split failed")
    };
    let child_reporter = prompt_reporter(&fixture.http, child.pane_id, child.run_id).await;
    let child_session = SessionId::parse("waiting-child").unwrap();
    child_reporter
        .send(Event::Start {
            engine: Engine::Claude,
            session: child_session.clone(),
            source: EventSource::Startup,
        })
        .await;
    child_reporter
        .send(Event::InputActivity {
            engine: Engine::Claude,
            session: child_session,
            state: sodashitsu_protocol::agent_report::InputActivity::Waiting,
        })
        .await;
    let mut ws_request = format!("ws://{}/api/v1/ws", fixture.http.server.address())
        .into_client_request()
        .unwrap();
    ws_request
        .headers_mut()
        .insert("cookie", fixture.http.cookie.parse().unwrap());
    ws_request
        .headers_mut()
        .insert("origin", fixture.http.server.url().parse().unwrap());
    ws_request
        .headers_mut()
        .insert("sec-websocket-protocol", "soda.v1".parse().unwrap());
    let (mut socket, _) = tokio_tungstenite::connect_async(ws_request).await.unwrap();
    socket.next().await.unwrap().unwrap(); // welcome
    let (image_gate, image_release) = context.pause_next_image_check_for_test();
    let panes = shared.panes.clone();
    let action = request(Some(notice.notice_id));
    let pending_action = tokio::spawn(async move { panes.notification(action).await });
    image_gate.entered().await;
    let watch_id = Uuid::new_v4();
    socket.send(Message::Text(json!({"id":1,"method":"notification_live_subscribe","params":{"workspace_id":fixture.workspace,"watch_id":watch_id}}).to_string().into())).await.unwrap();
    let live: Value =
        serde_json::from_str(socket.next().await.unwrap().unwrap().to_text().unwrap()).unwrap();
    let rows = live["result"]["notices"].as_array().unwrap();
    assert!(
        rows.iter()
            .any(|row| row["kind"] == "completed"
                && row["notice_id"] == notice.notice_id.to_string())
    );
    assert!(
        rows.iter()
            .any(|row| row["kind"] == "waiting" && row["pane_id"] == child.pane_id.to_string())
    );
    tokio::time::sleep(sodashitsu_pty::INPUT_PROOF_FRESHNESS + Duration::from_millis(20)).await;
    image_release.send(()).unwrap();
    assert!(pending_action.await.unwrap().is_err());

    // A report accepted during a held physical check must revoke this same
    // completed UUID without waiting for the image worker to return.
    let (image_gate, image_release) = context.pause_next_image_check_for_test();
    let panes = shared.panes.clone();
    let action = request(Some(notice.notice_id));
    let pending_action = tokio::spawn(async move { panes.notification(action).await });
    image_gate.entered().await;
    tokio::time::timeout(
        WAIT,
        fixture.report(&session, "next", CodexTurnActivity::Continued),
    )
    .await
    .expect("Continued must not wait for the image check");
    image_release.send(()).unwrap();
    assert!(
        pending_action
            .await
            .unwrap()
            .and_then(|candidate| candidate.publish(|| ()))
            .is_err()
    );
    let changed: Value = tokio::time::timeout(WAIT, async {
        loop {
            let message = socket.next().await.unwrap().unwrap();
            let value: Value = serde_json::from_str(message.to_text().unwrap()).unwrap();
            if value["event"] == "notification_live_changed" {
                break value;
            }
        }
    })
    .await
    .expect("live removal must arrive");
    assert_eq!(changed["watch_id"], watch_id.to_string());
    let remaining = changed["notices"].as_array().unwrap();
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0]["kind"], "waiting");
    assert_eq!(remaining[0]["pane_id"], child.pane_id.to_string());
    assert!(
        shared
            .panes
            .notification(request(Some(notice.notice_id)))
            .await
            .is_err()
    );
    socket
        .send(Message::Text(
            json!({"id":2,"method":"notification_state","params":{}})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
    let state: Value =
        serde_json::from_str(socket.next().await.unwrap().unwrap().to_text().unwrap()).unwrap();
    assert_eq!(state["id"], 2);
    drop(socket);
    shared
        .panes
        .call(
            secret.clone(),
            crate::runtime::panes::Operation::Stop(child.pane_id, child.run_id, grant.clone()),
        )
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;

    drop(lease);
    fixture.http.finish().await;
}

#[tokio::test]
async fn replaced_run_cannot_adopt_a_held_completion_image() {
    use sodashitsu_protocol::pane_invocation::{
        Capability, Operation as Invocation, Reply, Request as InvocationRequest,
    };
    let fixture = Fixture::new().await;
    fixture.show_composer().await;
    let context = fixture.panes().agent_context();
    let initial_reads = context.physical_reads_for_test();
    let (gate, release) = context.pause_next_image_check_for_test();
    let session = SessionId::parse("replace-session").unwrap();
    for event in [
        Event::Start {
            engine: Engine::Codex,
            session: session.clone(),
            source: EventSource::Startup,
        },
        Event::CodexTurn {
            session: session.clone(),
            turn: TurnId::parse("turn").unwrap(),
            activity: CodexTurnActivity::Submitted,
        },
        Event::CodexTurn {
            session,
            turn: TurnId::parse("turn").unwrap(),
            activity: CodexTurnActivity::Stopped,
        },
    ] {
        let mut request = InvocationRequest::status(
            fixture.reporter.target,
            Capability::new(*fixture.reporter.capability.bytes()),
        );
        request.operation = Invocation::AgentReport(event);
        fs::write(fixture.directory.join("report-pending"), request.encode()).unwrap();
        fs::rename(
            fixture.directory.join("report-pending"),
            fixture.directory.join("report-request"),
        )
        .unwrap();
        let path = fixture.directory.join("report-response");
        until(|| path.exists()).await;
        assert_eq!(
            Reply::parse(&fs::read(&path).unwrap()).unwrap(),
            Reply::ReportAccepted(fixture.reporter.target)
        );
        fs::remove_file(path).unwrap();
    }
    gate.entered().await;
    let shared = &fixture.http.server.shared;
    let secret = fixture.http.secret();
    let lease = shared
        .clients
        .register(&shared.auth, secret.clone())
        .unwrap();
    let grant = lease.grant(&shared.auth).unwrap();
    shared
        .panes
        .call(
            secret.clone(),
            crate::runtime::panes::Operation::Stop(fixture.pane, fixture.run, grant),
        )
        .await
        .unwrap();
    shared
        .panes
        .call(
            secret.clone(),
            crate::runtime::panes::Operation::Start(fixture.pane),
        )
        .await
        .unwrap();
    let status = shared
        .panes
        .call(
            secret,
            crate::runtime::panes::Operation::Status(fixture.pane),
        )
        .await
        .unwrap();
    let new_run = Uuid::parse_str(status["run_id"].as_str().unwrap()).unwrap();
    assert_ne!(new_run, fixture.run);
    release.send(()).unwrap();
    tokio::time::sleep(Duration::from_millis(650)).await;
    assert!(
        !fixture
            .panes()
            .completion_ready_for_test(fixture.pane)
            .await
    );
    assert_eq!(context.physical_reads_for_test(), initial_reads + 1);
    drop(lease);
    fixture.http.finish().await;
}

pub(in crate::runtime) struct Fixture {
    pub(in crate::runtime) http: AgentHttpFixture,
    pub(in crate::runtime) workspace: Uuid,
    pub(in crate::runtime) pane: Uuid,
    pub(in crate::runtime) run: Uuid,
    directory: PathBuf,
    reporter: PromptReporter,
}

impl Fixture {
    pub(in crate::runtime) async fn new() -> Self {
        let http = AgentHttpFixture::new().await;
        let directory = http.root.join("scheduled-pane");
        fs::create_dir(&directory).unwrap();
        let program = directory.join("codex");
        fs::copy("/usr/bin/python3", &program).unwrap();
        let driver = directory.join("probe.py");
        fs::write(&driver, include_str!("scheduled_fixture.py")).unwrap();
        let shell = directory.join("enter");
        fs::write(
            &shell,
            format!(
                "#!/bin/bash\nset -m\n'{}' '{}'\n",
                program.display(),
                driver.display()
            ),
        )
        .unwrap();
        fs::set_permissions(&shell, fs::Permissions::from_mode(0o700)).unwrap();
        let base = http.server.url();
        let response = http
            .client
            .post(format!("{base}/api/v1/workspaces"))
            .header("cookie", &http.cookie)
            .json(&json!({"cwd":directory, "shell":shell}))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 201);
        let value: Value = response.json().await.unwrap();
        let identifier = |name: &str| Uuid::parse_str(value[name].as_str().unwrap()).unwrap();
        let workspace = identifier("workspace_id");
        let pane = identifier("pane_id");
        let status = http
            .client
            .get(format!("{base}/api/v1/panes/{pane}/status"))
            .header("cookie", &http.cookie)
            .send()
            .await
            .unwrap()
            .json::<Value>()
            .await
            .unwrap();
        let run = Uuid::parse_str(status["run_id"].as_str().unwrap()).unwrap();
        let reporter = prompt_reporter(&http, pane, run).await;
        let fixture = Self {
            http,
            workspace,
            pane,
            run,
            directory,
            reporter,
        };
        until(|| fixture.directory.join("received").exists()).await;
        fixture
    }

    fn panes(&self) -> &Hub {
        &self.http.server.shared.panes
    }

    pub(in crate::runtime) async fn report(
        &self,
        session: &SessionId,
        turn: &str,
        activity: CodexTurnActivity,
    ) {
        self.reporter
            .send(Event::CodexTurn {
                session: session.clone(),
                turn: TurnId::parse(turn).unwrap(),
                activity,
            })
            .await;
    }

    pub(in crate::runtime) async fn waiting(&self, session: &SessionId, turn: &str, start: bool) {
        if start {
            self.reporter
                .send(Event::Start {
                    engine: Engine::Codex,
                    session: session.clone(),
                    source: EventSource::Startup,
                })
                .await;
        }
        self.report(session, turn, CodexTurnActivity::Submitted)
            .await;
        self.report(session, turn, CodexTurnActivity::Stopped).await;
    }

    async fn scope(&self, store: &mut Store, text: &str) -> Arc<PromptScope> {
        let target = self
            .panes()
            .scheduled_prompt_target(self.pane, Instant::now() + WAIT)
            .await
            .unwrap();
        let clock = UtcMillis::new(1000).unwrap();
        let job = ScheduleId::new(Uuid::new_v4()).unwrap();
        let run = ScheduleId::new(Uuid::new_v4()).unwrap();
        let draft = Draft::new(
            "schedule".into(),
            false,
            Trigger::Once { at_ms: clock },
            Action::Agent {
                pane_id: ScheduleId::new(self.pane).unwrap(),
                text: text.to_owned(),
            },
            10,
        )
        .unwrap();
        let added = store.snapshot().insert(job, draft, clock).unwrap();
        let started = added
            .start(job, run, StartMode::Manual, clock)
            .unwrap()
            .unwrap();
        let committed = store.publish_agent(started).await.unwrap();
        PromptScope::scheduled(target, committed, Instant::now() + WAIT).unwrap()
    }

    async fn observed(&self, scope: &Arc<PromptScope>) -> super::super::PromptActor {
        tokio::time::timeout(WAIT, async {
            loop {
                if let Some(actor) = scope.observe_idle(self.panes()).await {
                    break actor;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap()
    }

    pub(in crate::runtime) async fn show_composer(&self) {
        fs::write(self.directory.join("show-composer"), "").unwrap();
        self.wait_terminal(|terminal| {
            screen_has(terminal, "? for shortcuts")
                && !screen_has(terminal, "scheduled composer text")
        })
        .await;
    }

    pub(in crate::runtime) async fn enable_bracketed_paste(&self) {
        fs::write(self.directory.join("enable-bracketed-paste"), "").unwrap();
        self.wait_terminal(|terminal| terminal["bracketed_paste"] == true)
            .await;
    }

    pub(in crate::runtime) async fn redraw_body(&self) {
        fs::write(self.directory.join("redraw-body"), "").unwrap();
        self.wait_terminal(|terminal| screen_has(terminal, "scheduled composer text"))
            .await;
    }

    pub(in crate::runtime) async fn show_blocker(&self) {
        fs::write(self.directory.join("switch-to-approval"), "").unwrap();
        self.wait_terminal(|terminal| {
            screen_has(terminal, "Would you like to run the following command?")
        })
        .await;
    }

    async fn wait_terminal(&self, predicate: impl Fn(&Value) -> bool) {
        tokio::time::timeout(WAIT, async {
            loop {
                let detail: Value = self
                    .http
                    .client
                    .get(format!(
                        "{}/api/v1/panes/{}",
                        self.http.server.url(),
                        self.pane
                    ))
                    .header("cookie", &self.http.cookie)
                    .send()
                    .await
                    .unwrap()
                    .error_for_status()
                    .unwrap()
                    .json()
                    .await
                    .unwrap();
                if predicate(&detail["terminal"]) {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
    }

    pub(in crate::runtime) fn received(&self) -> Vec<u8> {
        fs::read(self.directory.join("received")).unwrap()
    }
}

async fn until(mut condition: impl FnMut() -> bool) {
    tokio::time::timeout(WAIT, async {
        while !condition() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn scheduled_current_agent_scope_requires_the_original_run_and_empty_foreground() {
    let fixture = Fixture::new().await;
    let shared = &fixture.http.server.shared;
    let mut store = Store::load(shared.files.clone(), UtcMillis::new(1000).unwrap())
        .await
        .unwrap();
    assert!(matches!(
        fixture
            .panes()
            .scheduled_prompt_target(fixture.pane, Instant::now() + WAIT)
            .await,
        Err(Error::Conflict)
    ));
    let session = SessionId::parse("schedule-session").unwrap();
    fixture.waiting(&session, "schedule-initial", true).await;
    let blocked = fixture.scope(&mut store, "existing scene").await;
    assert!(blocked.observe_idle(fixture.panes()).await.is_none());
    assert!(fixture.received().is_empty());

    let request = Request::new(fixture.workspace, fixture.pane, fixture.run).unwrap();
    let context = fixture.panes().agent_context();
    let target = context.bind_scheduled(blocked.clone(), request).unwrap();
    assert!(!target.is_local_session());
    assert!(matches!(
        fixture
            .panes()
            .read_agent_report(target, ReportKind::Parent)
            .await,
        Err(agents::Failure::Unauthorized)
    ));
    let wrong = Request::new(fixture.workspace, fixture.pane, Uuid::new_v4()).unwrap();
    assert!(matches!(
        context.bind_scheduled(blocked.clone(), wrong),
        Err(agents::Failure::Unauthorized)
    ));
    let current = fixture.panes().prompt_agent(blocked.clone()).await.unwrap();
    let generation = current.candidate.unwrap();
    assert!(matches!(
        fixture
            .panes()
            .submit_scheduled_prompt(
                blocked.clone(),
                PromptReadiness {
                    generation,
                    observed: None
                }
            )
            .await,
        Err(Error::Conflict)
    ));
    assert!(fixture.received().is_empty());

    let ended = tokio::spawn({
        let blocked = blocked.clone();
        async move { blocked.scheduled_ended().await }
    });
    tokio::task::yield_now().await;
    assert!(!ended.is_finished());
    let later = SessionId::parse("schedule-later-session").unwrap();
    fixture.waiting(&later, "schedule-later", true).await;
    tokio::time::timeout(Duration::from_secs(1), ended)
        .await
        .unwrap()
        .unwrap();
    assert!(blocked.with_current(|| ()).is_none());
    assert!(matches!(
        fixture.panes().prompt_agent(blocked).await,
        Err(Error::Closed | Error::Conflict)
    ));
    let plain = fixture.scope(&mut store, "line one\nline two\tend").await;
    fixture.show_composer().await;
    let browser = context.caller(fixture.http.secret()).unwrap();
    let one = context
        .admit(context.bind(browser.clone(), request).unwrap())
        .unwrap();
    let two = context
        .admit(context.bind(browser, request).unwrap())
        .unwrap();
    let reads = context.physical_reads_for_test();
    assert!(plain.observe_idle(fixture.panes()).await.is_none());
    assert_eq!(context.physical_reads_for_test(), reads);
    drop((one, two));
    let actor = fixture.observed(&plain).await;
    let current = fixture.panes().prompt_agent(plain.clone()).await.unwrap();
    assert!(current.session.as_ref() == Some(&later));
    assert!(matches!(
        fixture
            .panes()
            .submit_scheduled_prompt(
                plain,
                PromptReadiness {
                    generation: current.candidate.unwrap(),
                    observed: Some(actor),
                }
            )
            .await,
        Err(Error::InvalidInput)
    ));
    assert!(fixture.received().is_empty());

    fixture.waiting(&later, "schedule-body", false).await;
    let partial = fixture
        .scope(&mut store, "this is the persisted scheduled message")
        .await;
    let actor = fixture.observed(&partial).await;
    let current = fixture.panes().prompt_agent(partial.clone()).await.unwrap();
    let pending = fixture
        .panes()
        .submit_scheduled_prompt(
            partial.clone(),
            PromptReadiness {
                generation: current.candidate.unwrap(),
                observed: Some(actor),
            },
        )
        .await
        .unwrap();
    let body = partial.scheduled_text().unwrap().as_bytes();
    until(|| fixture.received().len() >= body.len()).await;
    fixture
        .report(&later, "schedule-body", CodexTurnActivity::Continued)
        .await;
    assert_eq!(
        tokio::time::timeout(WAIT, pending.wait()).await.unwrap(),
        InputWrite::Partial(body.len())
    );
    assert_eq!(fixture.received(), body);
    fixture.waiting(&later, "schedule-retry", false).await;
    let next = fixture
        .panes()
        .prompt_agent(partial.clone())
        .await
        .unwrap()
        .candidate
        .unwrap();
    let proof = fixture.observed(&partial).await;
    assert!(matches!(
        fixture
            .panes()
            .submit_scheduled_prompt(
                partial.clone(),
                PromptReadiness {
                    generation: next,
                    observed: Some(proof),
                }
            )
            .await,
        Err(Error::Conflict)
    ));
    assert_eq!(fixture.received(), body);
    partial.revoke_scheduled();
    tokio::time::timeout(WAIT, partial.scheduled_ended())
        .await
        .unwrap();
    assert!(partial.with_current(|| ()).is_none());
    fixture.http.finish().await;
}

fn screen_has(terminal: &Value, expected: &str) -> bool {
    terminal["screen"].as_array().is_some_and(|rows| {
        rows.iter()
            .any(|line| line.as_str().is_some_and(|line| line.contains(expected)))
    })
}
