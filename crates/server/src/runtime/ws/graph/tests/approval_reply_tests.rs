use super::*;
use crate::runtime::pane_invocation::test_reporter::PromptReporter;
use sodashitsu_agent_observation::Evidence;
use sodashitsu_protocol::pane_invocation::{
    Capability, Failure, Operation, Reply, Request as PaneRequest,
    approval_reply::{Decision, Outcome, Request},
};
use std::path::PathBuf;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::UnixStream,
};

struct Delivered {
    source: PromptReporter,
    recipient: PromptReporter,
    request_id: Uuid,
    source_bytes: PathBuf,
    source_mode: PathBuf,
    recipient_mode: PathBuf,
}

async fn delegate(fixture: &AgentHttpFixture, socket: &mut Socket) -> Delivered {
    let (source, source_bytes, source_mode) =
        crate::runtime::test_graph_pty::recording_key_agent(&fixture.root.join("approval-source"));
    let (recipient, notice, recipient_mode) = crate::runtime::test_graph_pty::recording_key_agent(
        &fixture.root.join("approval-recipient"),
    );
    let (from, run) = graph_web_start_pane(fixture, socket, source).await;
    let (to, to_run) = graph_web_start_pane(fixture, socket, recipient).await;
    send(
        socket,
        edit(
            2,
            0,
            vec![json!({
                "op":"add","from":from,"to":to,"limit":1,
                "rule":{"kind":"approval","mode":"delegate","output_lines":5},
            })],
        ),
    )
    .await;
    let link = reply(socket, 2).await["result"]["links"][0]["id"].clone();
    let link_id = serde_json::from_value(link.clone()).unwrap();
    graph_screen_ready(fixture, from, Evidence::ScreenIdle).await;
    graph_screen_ready(fixture, to, Evidence::ScreenIdle).await;
    std::fs::write(&source_mode, b"show").unwrap();
    let request_id = timeout(WAIT, async {
        loop {
            if let Some(id) = fixture
                .server
                .shared
                .panes
                .graph_approval_for_test(link_id)
                .await
            {
                break id;
            }
            tokio::time::sleep(Duration::from_millis(15)).await;
        }
    })
    .await
    .unwrap();
    let runs = recorded_history(socket, &link).await;
    assert_eq!(runs[0]["result"], "sent", "{runs:?}");
    let sent = timeout(WAIT, async {
        loop {
            let raw = std::fs::read(&notice).unwrap();
            if raw.ends_with(b"\x1b[201~\r") {
                break String::from_utf8(raw).unwrap();
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    assert!(sent.contains(&format!("sodactl agent reply-approval {request_id} ")));
    Delivered {
        source: prompt_reporter(fixture, from, run).await,
        recipient: prompt_reporter(fixture, to, to_run).await,
        request_id,
        source_bytes,
        source_mode,
        recipient_mode,
    }
}

async fn open(peer: &PromptReporter, request: Request) -> UnixStream {
    let mut socket = UnixStream::connect_addr(&peer.socket).await.unwrap();
    let mut message = PaneRequest::status(peer.target, Capability::new(*peer.capability.bytes()));
    message.operation = Operation::ApprovalReply(request);
    socket.write_all(&message.encode()).await.unwrap();
    socket
}

async fn read(mut socket: UnixStream, request: Request) -> Result<Outcome, Failure> {
    let mut line = Vec::new();
    timeout(WAIT, socket.read_to_end(&mut line))
        .await
        .unwrap()
        .unwrap();
    match Reply::parse(&line) {
        Some(Reply::Rejected(reason)) => Err(reason),
        _ => Ok(Outcome::parse(&line, request).expect("exact receipt for local approval")),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn approval_reply_requires_the_delivered_recipient_and_writes_each_decision_once() {
    for choice in [Decision::Approve, Decision::Cancel] {
        let fixture = AgentHttpFixture::new().await;
        let (mut socket, _) = connected(&fixture).await;
        let delivered = delegate(&fixture, &mut socket).await;
        let request = Request::new(delivered.request_id, choice).unwrap();
        assert_eq!(
            read(open(&delivered.source, request).await, request).await,
            Err(Failure::NotFound)
        );
        assert!(std::fs::read(&delivered.source_bytes).unwrap().is_empty());
        let (first, second) = tokio::join!(
            open(&delivered.recipient, request),
            open(&delivered.recipient, request)
        );
        let (first, second) = tokio::join!(read(first, request), read(second, request));
        assert_eq!(
            [first, second]
                .iter()
                .filter(|result| **result == Ok(Outcome::Written))
                .count(),
            1,
            "{first:?}, {second:?}"
        );
        assert_eq!(
            read(open(&delivered.recipient, request).await, request).await,
            Err(Failure::NotFound)
        );
        wait_for_graph_bytes(&delivered.source_bytes, &[choice.byte()]).await;
        drop(socket);
        fixture.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn approval_reply_stops_after_socket_close_or_unread_approval_output() {
    for unread in [false, true] {
        let fixture = AgentHttpFixture::new().await;
        let (mut socket, _) = connected(&fixture).await;
        let delivered = delegate(&fixture, &mut socket).await;
        let request = Request::new(delivered.request_id, Decision::Approve).unwrap();
        let (preparing, release) = fixture
            .server
            .shared
            .agents
            .pause_next_image_check_for_test();
        let mut attempt = open(&delivered.recipient, request).await;
        preparing.entered().await;
        if unread {
            let owner = fixture
                .server
                .shared
                .panes
                .graph_owner_for_test(delivered.source.target.pane_id)
                .await
                .unwrap();
            owner.pause_read_for_test(true).await;
            std::fs::write(delivered.source_mode.with_file_name("repaint"), b"idle").unwrap();
            timeout(WAIT, async {
                while !delivered.source_mode.with_file_name("repainted").exists() {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            })
            .await
            .unwrap();
            release.send(()).unwrap();
            let actual = read(attempt, request).await;
            owner.pause_read_for_test(false).await;
            assert_eq!(actual, Ok(Outcome::Unwritten));
        } else {
            attempt.shutdown().await.unwrap();
            let mut receipt = Vec::new();
            timeout(WAIT, attempt.read_to_end(&mut receipt))
                .await
                .unwrap()
                .unwrap();
            release.send(()).unwrap();
            assert!(receipt.is_empty());
        }
        assert_eq!(
            read(open(&delivered.recipient, request).await, request).await,
            Err(Failure::NotFound)
        );
        assert!(std::fs::read(&delivered.source_bytes).unwrap().is_empty());
        drop(socket);
        fixture.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn approval_reply_cannot_be_redeemed_by_a_replacement_in_the_same_recipient_run() {
    let fixture = AgentHttpFixture::new().await;
    let (mut socket, _) = connected(&fixture).await;
    let delivered = delegate(&fixture, &mut socket).await;
    let owner = fixture
        .server
        .shared
        .panes
        .graph_owner_for_test(delivered.recipient.target.pane_id)
        .await
        .unwrap();
    let previous = owner.state().await.unwrap().agent_id;
    std::fs::write(
        delivered
            .recipient_mode
            .with_file_name("replacement")
            .join("go"),
        b"exec",
    )
    .unwrap();
    timeout(WAIT, async {
        loop {
            if owner
                .state()
                .await
                .is_some_and(|current| current.agent_id != previous)
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    let request = Request::new(delivered.request_id, Decision::Approve).unwrap();
    let outcome = read(open(&delivered.recipient, request).await, request).await;
    assert!(
        matches!(outcome, Err(Failure::NotFound | Failure::Conflict)),
        "{outcome:?}"
    );
    assert!(std::fs::read(&delivered.source_bytes).unwrap().is_empty());
    drop(socket);
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn relocation_revokes_delivered_approval_for_the_old_membership() {
    use crate::runtime::panes::Operation as PaneOperation;
    use sodashitsu_protocol::local_tui::{
        ArrangementScreen, DisplayedRun, TabManagementFocus, TransferDestination, TransferReply,
        TransferRequest, TransferResult,
    };
    let fixture = AgentHttpFixture::new().await;
    let (mut socket, connection) = connected(&fixture).await;
    let delivered = delegate(&fixture, &mut socket).await;
    let pane = delivered.recipient.target.pane_id;
    let run = delivered.recipient.target.run_id;
    let document = fixture.server.shared.panes.source().current().unwrap();
    let (workspace, tab) = document
        .snapshot()
        .workspaces
        .iter()
        .find_map(|ws| {
            ws.tabs
                .iter()
                .find(|tab| tab.panes.iter().any(|p| p.id == pane))
                .map(|tab| (ws, tab))
        })
        .unwrap();
    let screen = ArrangementScreen {
        workspace_id: workspace.id,
        tab_id: tab.id,
        selected_pane_id: pane,
        layout_digest: sodashitsu_domain::terminal_layout_digest(
            &tab.layout,
            tab.zoomed_pane_id,
            [pane],
        )
        .unwrap(),
        visible_runs: vec![DisplayedRun {
            pane_id: pane,
            run_id: run,
        }],
        input: Some(DisplayedRun {
            pane_id: pane,
            run_id: run,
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
    let secret = crate::auth::Secret::parse(fixture.cookie.split_once('=').unwrap().1).unwrap();
    let grant = fixture
        .server
        .shared
        .clients
        .connection(&fixture.server.shared.auth, secret.clone(), connection)
        .unwrap();
    let old_request = sodashitsu_agent_observation::Request::new(workspace.id, pane, run).unwrap();
    let old_target = fixture
        .server
        .shared
        .agents
        .bind(
            fixture.server.shared.agents.caller(secret.clone()).unwrap(),
            old_request,
        )
        .unwrap();
    let old_scope = fixture
        .server
        .shared
        .panes
        .binding_scope(old_target.clone())
        .await
        .unwrap();
    assert!(old_scope.check_run().is_ok());
    let id = |value: Uuid| sodashitsu_tasks::Id::parse(&value.to_string()).unwrap();
    let old_location = sodashitsu_tasks::operator::Location {
        workspace: id(workspace.id),
        tab: id(tab.id),
        pane: id(pane),
        run: id(run),
    };
    assert!(
        fixture
            .server
            .shared
            .panes
            .operator_binding_run(old_location)
            .await
            .is_ok()
    );

    let call = async |request| {
        fixture
            .server
            .shared
            .panes
            .call(
                secret.clone(),
                PaneOperation::TransferTerminalPane(request, grant.clone()),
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
        panic!("begin: {begun:?}")
    };
    let choice = targets
        .iter()
        .find(|target| target.workspace_id == fixture.workspace)
        .unwrap()
        .choices
        .iter()
        .find(|choice| matches!(choice.destination, TransferDestination::NewTab { .. }))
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
        panic!("prepare: {prepared:?}")
    };
    let new_tab = plan.reserved_id;
    let result: TransferReply =
        serde_json::from_value(call(TransferRequest::Apply { plan }).await).unwrap();
    assert!(
        matches!(
            result,
            TransferReply::Ok {
                result: TransferResult::Applied { .. }
            }
        ),
        "{result:?}"
    );
    assert!(
        fixture
            .server
            .shared
            .panes
            .operator_binding_run(old_location)
            .await
            .is_err()
    );
    let new_location = sodashitsu_tasks::operator::Location {
        workspace: id(fixture.workspace),
        tab: id(new_tab),
        pane: id(pane),
        run: id(run),
    };
    assert!(
        fixture
            .server
            .shared
            .panes
            .operator_binding_run(new_location)
            .await
            .is_ok()
    );
    assert!(old_scope.check_run().is_err());
    assert!(old_target.check().is_err());
    let new_request =
        sodashitsu_agent_observation::Request::new(fixture.workspace, pane, run).unwrap();
    let new_target = fixture
        .server
        .shared
        .agents
        .bind(
            fixture.server.shared.agents.caller(secret.clone()).unwrap(),
            new_request,
        )
        .unwrap();
    assert!(
        fixture
            .server
            .shared
            .panes
            .binding_scope(new_target)
            .await
            .unwrap()
            .check_run()
            .is_ok()
    );
    let request = Request::new(delivered.request_id, Decision::Approve).unwrap();
    assert_eq!(
        read(open(&delivered.recipient, request).await, request).await,
        Err(Failure::NotFound)
    );
    assert!(std::fs::read(&delivered.source_bytes).unwrap().is_empty());
    drop(socket);
    fixture.finish().await;
}
