use super::*;
use sodashitsu_protocol::graph_agent::{FRAME_BYTES, Request, Response};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

async fn send(stream: &mut crate::runtime::bridge::stream::MuxStream, request: Request) {
    let bytes = serde_json::to_vec(&request).unwrap();
    stream
        .write_all(&(bytes.len() as u32).to_be_bytes())
        .await
        .unwrap();
    stream.write_all(&bytes).await.unwrap();
    stream.flush().await.unwrap();
}
async fn receive(stream: &mut crate::runtime::bridge::stream::MuxStream) -> Response {
    let len = stream.read_u32().await.unwrap() as usize;
    assert!(len <= FRAME_BYTES);
    let mut bytes = vec![0; len];
    stream.read_exact(&mut bytes).await.unwrap();
    Response::parse(&bytes).unwrap()
}

#[tokio::test]
async fn graph_agent_role_is_isolated_and_catalog_uses_actual_b_source() {
    let f = Fixture::new().await;
    let mut connection = f.connection().await;
    let terminal = connection.realm(Role::TerminalClient).await;
    let graph = connection.realm(Role::GraphAgent).await;
    assert!(matches!(
        connection
            .try_open(terminal.realm_id, ChannelKind::GraphAgent)
            .await,
        Err(ErrorCode::Unauthorized)
    ));
    assert!(matches!(
        connection.try_open(graph.realm_id, ChannelKind::Ws).await,
        Err(ErrorCode::Unauthorized)
    ));
    let mut stream = connection
        .open(graph.realm_id, ChannelKind::GraphAgent)
        .await;
    send(&mut stream, Request::Catalog { request_id: 1 }).await;
    let Response::Catalog {
        request_id: 1,
        sequence: 1,
        panes,
        ..
    } = receive(&mut stream).await
    else {
        panic!("catalog reply")
    };
    assert!(
        panes
            .iter()
            .any(|pane| pane.workspace_id == f.f.workspace && pane.pane_id == f.f.pane)
    );
    let response = f.f.client.post(format!("{}/api/v1/workspace-operations", f.f.server.url()))
        .header("cookie", &f.f.cookie).json(&serde_json::json!({"op":"add_tab","workspace_id":f.f.workspace,"cwd":f.f.root.to_str().unwrap(),"shell":"/bin/cat"})).send().await.unwrap();
    assert_eq!(response.status(), 200);
    let mut byte = [0u8; 1];
    let closed = tokio::time::timeout(std::time::Duration::from_secs(5), stream.read(&mut byte))
        .await
        .unwrap();
    assert!(closed.is_err() || matches!(closed, Ok(0)));
    drop(stream);
    connection.finish().await;
    f.finish().await;
}

#[tokio::test]
async fn watched_catalog_reuses_lane_after_actual_source_change() {
    let f = Fixture::new().await;
    let mut connection = f.connection().await;
    let graph = connection.realm(Role::GraphAgent).await;
    let mut stream = connection
        .open(graph.realm_id, ChannelKind::GraphAgent)
        .await;
    send(&mut stream, Request::WatchCatalog { request_id: 7 }).await;
    let Response::Catalog {
        request_id: 7,
        sequence: 1,
        panes,
        ..
    } = receive(&mut stream).await
    else {
        panic!("first catalog")
    };
    assert!(panes.iter().any(|pane| pane.pane_id == f.f.pane));
    send(
        &mut stream,
        Request::CatalogAck {
            request_id: 7,
            sequence: 1,
        },
    )
    .await;
    let response = f.f.client.post(format!("{}/api/v1/workspace-operations", f.f.server.url()))
        .header("cookie", &f.f.cookie).json(&serde_json::json!({"op":"add_tab","workspace_id":f.f.workspace,"cwd":f.f.root.to_str().unwrap(),"shell":"/bin/cat"})).send().await.unwrap();
    assert_eq!(response.status(), 200);
    let next = tokio::time::timeout(std::time::Duration::from_secs(5), receive(&mut stream))
        .await
        .unwrap();
    let Response::Catalog {
        request_id: 7,
        sequence: 2,
        panes: next_panes,
        ..
    } = next
    else {
        panic!("next catalog")
    };
    assert!(next_panes.len() > panes.len());
    send(
        &mut stream,
        Request::CatalogAck {
            request_id: 7,
            sequence: 2,
        },
    )
    .await;
    drop(stream);
    connection.finish().await;
    f.finish().await;
}

// A reader that is finished with a catalog must be able to retire its stream
// without waiting for another source change or terminating the physical link.
#[tokio::test]
async fn catalog_channels_retire_after_peer_half_close_without_source_change() {
    let f = Fixture::new().await;
    let mut connection = f.connection().await;
    let graph = connection.realm(Role::GraphAgent).await;
    for watched in [false, true] {
        let mut stream = connection
            .open(graph.realm_id, ChannelKind::GraphAgent)
            .await;
        let request = if watched {
            Request::WatchCatalog { request_id: 7 }
        } else {
            Request::Catalog { request_id: 7 }
        };
        send(&mut stream, request).await;
        assert!(matches!(
            receive(&mut stream).await,
            Response::Catalog {
                request_id: 7,
                sequence: 1,
                ..
            }
        ));
        if watched {
            send(
                &mut stream,
                Request::CatalogAck {
                    request_id: 7,
                    sequence: 1,
                },
            )
            .await;
        }
        let retired = stream.retired();
        drop(stream);
        assert!(
            tokio::time::timeout(std::time::Duration::from_secs(5), retired)
                .await
                .unwrap()
        );
        assert!(connection.handle.status().borrow().is_none());
    }
    // A fresh actual channel also confirms that this was channel retirement,
    // not a physical connection failure.
    let mut stream = connection
        .open(graph.realm_id, ChannelKind::GraphAgent)
        .await;
    send(&mut stream, Request::Catalog { request_id: 8 }).await;
    assert!(matches!(
        receive(&mut stream).await,
        Response::Catalog { request_id: 8, .. }
    ));
    drop(stream);
    connection.finish().await;
    f.finish().await;
}

#[tokio::test]
async fn approval_commit_cannot_start_a_graph_agent_stream() {
    let f = Fixture::new().await;
    let mut connection = f.connection().await;
    let graph = connection.realm(Role::GraphAgent).await;
    let mut stream = connection
        .open(graph.realm_id, ChannelKind::GraphAgent)
        .await;
    send(
        &mut stream,
        Request::ApprovalCommit {
            request_id: 1,
            offer_id: uuid::Uuid::new_v4(),
            remaining_ms: 1000,
        },
    )
    .await;
    let mut byte = [0u8; 1];
    let closed = tokio::time::timeout(std::time::Duration::from_secs(5), stream.read(&mut byte))
        .await
        .unwrap();
    assert!(closed.is_err() || matches!(closed, Ok(0)));
    drop(stream);
    let mut another = connection
        .open(graph.realm_id, ChannelKind::GraphAgent)
        .await;
    send(&mut another, Request::Catalog { request_id: 2 }).await;
    assert!(matches!(
        receive(&mut another).await,
        Response::Catalog { request_id: 2, .. }
    ));
    drop(another);
    connection.finish().await;
    f.finish().await;
}

// Uses the existing scheduled-input PTY fixture program: one real blocked
// source and one real idle recipient, each with its own owner and run.
async fn delegate_test_pane(f: &Fixture, name: &str) -> Uuid {
    use crate::runtime::pane_invocation::test_reporter::prompt_reporter;
    use sodashitsu_protocol::agent_report::{
        CodexTurnActivity, Engine, Event, SessionId, Source, TurnId,
    };
    use std::{fs, os::unix::fs::PermissionsExt, time::Duration};
    let dir = f.f.root.join(name);
    fs::create_dir(&dir).unwrap();
    fs::copy("/usr/bin/python3", dir.join("codex")).unwrap();
    fs::write(
        dir.join("probe.py"),
        include_str!("../../panes/prompt_input/scheduled_fixture.py"),
    )
    .unwrap();
    let shell = dir.join("enter");
    fs::write(
        &shell,
        format!(
            "#!/bin/bash\nset -m\n'{}' '{}'\n",
            dir.join("codex").display(),
            dir.join("probe.py").display()
        ),
    )
    .unwrap();
    fs::set_permissions(&shell, fs::Permissions::from_mode(0o700)).unwrap();
    let response =
        f.f.client
            .post(format!("{}/api/v1/workspaces", f.f.server.url()))
            .header("cookie", &f.f.cookie)
            .json(&serde_json::json!({"cwd":dir, "shell":shell}))
            .send()
            .await
            .unwrap();
    assert_eq!(response.status(), 201);
    let value: serde_json::Value = response.json().await.unwrap();
    let pane = Uuid::parse_str(value["pane_id"].as_str().unwrap()).unwrap();
    let status: serde_json::Value =
        f.f.client
            .get(format!("{}/api/v1/panes/{pane}/status", f.f.server.url()))
            .header("cookie", &f.f.cookie)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
    let run = Uuid::parse_str(status["run_id"].as_str().unwrap()).unwrap();
    let reporter = prompt_reporter(&f.f, pane, run).await;
    tokio::time::timeout(Duration::from_secs(7), async {
        while !dir.join("received").exists() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    fs::write(dir.join("show-composer"), "").unwrap();
    tokio::time::timeout(Duration::from_secs(7), async {
        while dir.join("show-composer").exists() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    let session = SessionId::parse(name).unwrap();
    reporter
        .send(Event::Start {
            engine: Engine::Codex,
            session: session.clone(),
            source: Source::Startup,
        })
        .await;
    for activity in [CodexTurnActivity::Submitted, CodexTurnActivity::Stopped] {
        reporter
            .send(Event::CodexTurn {
                session: session.clone(),
                turn: TurnId::parse("turn").unwrap(),
                activity,
            })
            .await;
    }
    pane
}

async fn delegate_sample(
    connection: &mut Connection,
    realm: Uuid,
    pane: Uuid,
    source_dir: Option<&std::path::Path>,
) -> (
    sodashitsu_protocol::graph_agent::Sample,
    crate::runtime::bridge::stream::MuxStream,
) {
    use sodashitsu_protocol::graph_agent::Evidence;
    use std::time::Duration;
    let mut stream = connection.open(realm, ChannelKind::GraphAgent).await;
    let mut last_sample = None;
    let result = tokio::time::timeout(Duration::from_secs(10), async {
        send(
            &mut stream,
            Request::Observe {
                request_id: 1,
                panes: vec![pane],
            },
        )
        .await;
        let mut sequence = match receive(&mut stream).await {
            Response::Baseline {
                request_id: 1,
                sequence,
                panes,
            } if panes == vec![pane] => sequence,
            response => panic!("unexpected observation baseline: {response:?}"),
        };
        let mut pane_sequence = None;
        let mut request_id = 1u64;
        let mut approval_requested = false;
        loop {
            request_id += 1;
            send(
                &mut stream,
                Request::Sample {
                    request_id,
                    pane_id: pane,
                },
            )
            .await;
            loop {
                match receive(&mut stream).await {
                    Response::Changed {
                        sequence: next,
                        pane_id,
                        ..
                    } => {
                        assert_eq!(
                            sequence.checked_add(1),
                            Some(next),
                            "out-of-order observation change"
                        );
                        sequence = next;
                        if pane_id == pane {
                            pane_sequence = Some(next);
                        }
                    }
                    Response::Sample {
                        request_id: actual,
                        sequence: sampled,
                        sample,
                    } => {
                        assert_eq!(actual, request_id, "wrong sample request");
                        last_sample = Some((
                            sampled,
                            sample
                                .as_ref()
                                .map(|s| (s.evidence, s.approval_round.is_some())),
                        ));
                        if sampled > sequence {
                            break;
                        }
                        assert!(
                            pane_sequence.is_none_or(|seen| sampled >= seen),
                            "stale pane sample"
                        );
                        if let Some(sample) = sample {
                            assert_eq!(sample.run.pane_id, pane, "wrong sampled pane");
                            if matches!(sample.evidence, Evidence::Idle) && !approval_requested {
                                if let Some(dir) = source_dir {
                                    std::fs::write(dir.join("switch-to-full-approval"), "")
                                        .unwrap();
                                    approval_requested = true;
                                } else {
                                    return sample;
                                }
                            } else if approval_requested
                                && matches!(sample.evidence, Evidence::Blocked)
                                && sample.approval_round.is_some()
                            {
                                return sample;
                            }
                        }
                        break;
                    }
                    response => panic!("unexpected observation response: {response:?}"),
                }
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await;
    let sample = result.unwrap_or_else(|_| {
        panic!(
            "delegate sample timed out (source={}): last={last_sample:?}",
            source_dir.is_some()
        )
    });
    (sample, stream)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn committed_recipient_peer_close_removes_exact_offer_and_retires_channel() {
    use std::time::Duration;
    let f = Fixture::new().await;
    let source_pane = delegate_test_pane(&f, "delegate-source").await;
    let recipient_pane = delegate_test_pane(&f, "delegate-recipient").await;
    let mut connection = f.connection().await;
    let graph = connection.realm(Role::GraphAgent).await;
    let (source, source_observer) = delegate_sample(
        &mut connection,
        graph.realm_id,
        source_pane,
        Some(&f.f.root.join("delegate-source")),
    )
    .await;
    let (recipient, recipient_observer) =
        delegate_sample(&mut connection, graph.realm_id, recipient_pane, None).await;
    let offer_id = id();
    let mut prepare = connection
        .open(graph.realm_id, ChannelKind::GraphAgent)
        .await;
    send(
        &mut prepare,
        Request::ApprovalPrepare {
            request_id: 1,
            offer_id,
            run: source.run,
            round: source.approval_round.unwrap(),
            lines: 100,
        },
    )
    .await;
    assert!(matches!(
        receive(&mut prepare).await,
        Response::ApprovalPrepared {
            can_reply: true,
            ..
        }
    ));
    let key = crate::runtime::panes::remote_approval_recipients::RecipientKey {
        pane: recipient.run.pane_id,
        run: recipient.run.run_id,
        offer: offer_id,
    };
    for _ in 0..2 {
        let mut delivery = connection
            .open(graph.realm_id, ChannelKind::GraphAgent)
            .await;
        send(
            &mut delivery,
            Request::ApprovalDeliver {
                request_id: 2,
                offer_id,
                run: recipient.run,
                text: "delegate notice".into(),
            },
        )
        .await;
        assert!(
            matches!(receive(&mut delivery).await, Response::ApprovalDelivered { offer_id: actual, .. } if actual == offer_id)
        );
        send(
            &mut delivery,
            Request::ApprovalCommit {
                request_id: 2,
                offer_id,
                remaining_ms: 60_000,
            },
        )
        .await;
        assert!(
            matches!(receive(&mut delivery).await, Response::ApprovalCommitted { offer_id: actual, .. } if actual == offer_id)
        );
        assert!(
            f.shared()
                .panes
                .remote_approval_contains_for_test(key)
                .await
                .unwrap()
        );
        let retired = delivery.retired();
        drop(delivery);
        assert!(
            tokio::time::timeout(Duration::from_secs(5), retired)
                .await
                .unwrap()
        );
        assert!(connection.handle.status().borrow().is_none());
        // Peer retirement can precede server cleanup. Observe the Hub's
        // exact key becoming absent before attempting the next delivery.
        tokio::time::timeout(Duration::from_secs(5), async {
            while f
                .shared()
                .panes
                .remote_approval_contains_for_test(key)
                .await
                .unwrap()
            {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
    }
    drop(prepare);
    drop(source_observer);
    drop(recipient_observer);
    let mut catalog = connection
        .open(graph.realm_id, ChannelKind::GraphAgent)
        .await;
    send(&mut catalog, Request::Catalog { request_id: 3 }).await;
    assert!(matches!(
        receive(&mut catalog).await,
        Response::Catalog { request_id: 3, .. }
    ));
    drop(catalog);
    connection.finish().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn armed_approval_source_retires_when_its_realm_closes() {
    use std::time::Duration;
    let f = Fixture::new().await;
    let pane = delegate_test_pane(&f, "realm-closed-source").await;
    let mut connection = f.connection().await;
    let graph = connection.realm(Role::GraphAgent).await;
    let (source, source_observer) = delegate_sample(
        &mut connection,
        graph.realm_id,
        pane,
        Some(&f.f.root.join("realm-closed-source")),
    )
    .await;
    let offer_id = id();
    let mut stream = connection
        .open(graph.realm_id, ChannelKind::GraphAgent)
        .await;
    send(
        &mut stream,
        Request::ApprovalPrepare {
            request_id: 1,
            offer_id,
            run: source.run,
            round: source.approval_round.unwrap(),
            lines: 100,
        },
    )
    .await;
    assert!(matches!(
        receive(&mut stream).await,
        Response::ApprovalPrepared {
            can_reply: true,
            ..
        }
    ));
    send(
        &mut stream,
        Request::ApprovalArm {
            request_id: 1,
            offer_id,
            remaining_ms: 60_000,
        },
    )
    .await;
    assert!(
        matches!(receive(&mut stream).await, Response::ApprovalArmed { offer_id: actual, .. } if actual == offer_id)
    );
    drop(source_observer);
    let retired = stream.retired();
    let close = id();
    connection
        .handle
        .send_link(&Control::RealmClose {
            request_id: close,
            realm_id: graph.realm_id,
        })
        .unwrap();
    let event = connection.event().await;
    assert!(
        matches!(event.control, Control::RealmClosed { request_id, realm_id } if request_id == close && realm_id == graph.realm_id)
    );
    event.completion.finish(Ok(()));
    // Keep our stream open until the server has closed its side. Dropping it
    // first would make peer closure, rather than realm revocation, end B.
    let mut byte = [0u8; 1];
    let closed = tokio::time::timeout(Duration::from_secs(5), stream.read(&mut byte))
        .await
        .unwrap();
    assert!(closed.is_err() || matches!(closed, Ok(0)));
    drop(stream);
    assert!(
        tokio::time::timeout(Duration::from_secs(5), retired)
            .await
            .unwrap()
    );
    let fresh = connection.realm(Role::GraphAgent).await;
    let mut catalog = connection
        .open(fresh.realm_id, ChannelKind::GraphAgent)
        .await;
    send(&mut catalog, Request::Catalog { request_id: 2 }).await;
    assert!(matches!(
        receive(&mut catalog).await,
        Response::Catalog { request_id: 2, .. }
    ));
    drop(catalog);
    connection.finish().await;
    f.finish().await;
}
