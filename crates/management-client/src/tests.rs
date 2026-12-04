use super::*;
use std::{cell::Cell, time::Duration};

#[test]
fn saved_note_reply_validates_distinct_shape_and_id() {
    let id = uuid::Uuid::from_u128(2);
    let mut reply = json!({"source":{"kind":"claude","session_id":"session-1","report_revision":uuid::Uuid::from_u128(1)},
        "notes":[{"id":id,"revision":1,"created_at_ms":1,"updated_at_ms":2,"title":"title","body":"body","tags":[],"group":""}],"saved_id":id});
    assert_eq!(parse_session_note_save(reply.clone()).unwrap().1, id);
    reply["saved_id"] = json!(uuid::Uuid::from_u128(3));
    assert_eq!(
        parse_session_note_save(reply.clone()),
        Err(CallError::InvalidReply)
    );
    reply["saved_id"] = json!(id);
    reply["extra"] = json!(true);
    assert_eq!(parse_session_note_save(reply), Err(CallError::InvalidReply));
}

#[tokio::test]
async fn tools_notification_is_opt_in_and_observed_before_reply() {
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    for enabled in [false, true] {
        let (client, server) = tokio::io::duplex(4096);
        let peer = tokio::spawn(async move {
            let mut ws = WebSocketStream::from_raw_socket(server, Role::Server, None).await;
            ws.send(Message::Text(
                json!({"event":"welcome","connection_id":uuid::Uuid::from_u128(1)})
                    .to_string()
                    .into(),
            ))
            .await
            .unwrap();
            ws.next().await.unwrap().unwrap();
            ws.send(Message::Text(json!({"event":"agent_conversation_source_changed","subscription_id":uuid::Uuid::from_u128(2)}).to_string().into())).await.unwrap();
            ws.send(Message::Text(
                json!({"id":1,"result":{}}).to_string().into(),
            ))
            .await
            .unwrap();
        });
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut socket = Socket::from_upgraded(client, deadline).await.unwrap();
        let notified = Arc::new(AtomicBool::new(false));
        if enabled {
            let flag = notified.clone();
            socket.observe_tools_source(move |id| {
                assert_eq!(id, uuid::Uuid::from_u128(2));
                flag.store(true, Ordering::SeqCst);
            });
        }
        let result = socket
            .call(Method::AgentSessionNotes, json!({}), deadline)
            .await;
        if enabled {
            assert_eq!(result.unwrap(), json!({}));
            assert!(notified.load(Ordering::SeqCst));
        } else {
            assert_eq!(result, Err(CallError::InvalidReply));
        }
        peer.await.unwrap();
    }
}

#[test]
fn tools_notification_requires_exact_shape_and_canonical_id() {
    for text in [
        r#"{"event":"agent_conversation_source_changed","subscription_id":"00000000-0000-0000-0000-000000000000"}"#,
        r#"{"event":"agent_conversation_source_changed","subscription_id":"00000000-0000-0000-0000-000000000002","extra":true}"#,
        r#"{"event":"agent_conversation_source_changed","subscription_id":"00000000-0000-0000-0000-000000000002","subscription_id":"00000000-0000-0000-0000-000000000002"}"#,
    ] {
        assert_eq!(tools_source_event(text), Err(CallError::InvalidReply));
    }
}

#[test]
fn rpc_envelopes_enforce_id_size_and_fixed_error_shape() {
    let good = r#"{"id":1,"result":{"x":true}}"#;
    assert_eq!(
        parse_reply(good, 1, good.len(), DEFAULT_NODES).unwrap(),
        Some(json!({"x":true}))
    );
    assert_eq!(
        parse_reply(good, 1, good.len() - 1, DEFAULT_NODES),
        Err(CallError::InvalidReply)
    );
    assert_eq!(
        parse_reply(good, 2, good.len(), DEFAULT_NODES),
        Err(CallError::InvalidReply)
    );
    assert_eq!(
        parse_reply(
            r#"{"id":1,"error":{"code":"transfer_sync_unknown"}}"#,
            1,
            512,
            DEFAULT_NODES
        ),
        Err(CallError::Rejected("transfer_sync_unknown".to_owned()))
    );
    for bad in [
        r#"{"id":1,"id":1,"result":{}}"#,
        r#"{"id":1,"event":"state_changed","result":{}}"#,
        r#"{"id":1,"result":{},"error":{"code":"transfer_result_unknown"}}"#,
        r#"{"id":1,"error":{"code":"transport failure"}}"#,
    ] {
        assert_eq!(
            parse_reply(bad, 1, 512, DEFAULT_NODES),
            Err(CallError::InvalidReply),
            "{bad}"
        );
    }
}

#[tokio::test(start_paused = true)]
async fn expired_deadline_precedes_ready_transport_on_the_same_poll() {
    let sent = Cell::new(false);
    let deadline = Instant::now() + Duration::from_secs(1);
    tokio::time::advance(Duration::from_secs(1)).await;
    assert_eq!(
        before_deadline(deadline, async {
            sent.set(true);
            "ready"
        })
        .await,
        None
    );
    assert!(!sent.get(), "deadline must precede the ready operation");
    let pending = Instant::now() + Duration::from_secs(1);
    assert_eq!(
        before_deadline(pending, async {
            sent.set(true);
            "ready"
        })
        .await,
        Some("ready")
    );
    assert!(sent.get());
}

#[tokio::test(start_paused = true)]
async fn pending_transport_is_not_repolled_when_readiness_arrives_after_deadline() {
    let ready = Cell::new(false);
    let polls = Cell::new(0);
    let future = before_deadline(
        Instant::now() + Duration::from_millis(1),
        poll_fn(|_| {
            polls.set(polls.get() + 1);
            if ready.get() {
                Poll::Ready("transport")
            } else {
                Poll::Pending
            }
        }),
    );
    tokio::pin!(future);
    assert_eq!(futures_util::poll!(future.as_mut()), Poll::Pending);
    assert_eq!(polls.get(), 1);
    tokio::time::advance(Duration::from_millis(1)).await;
    ready.set(true);
    assert_eq!(futures_util::poll!(future.as_mut()), Poll::Ready(None));
    assert_eq!(polls.get(), 1);
}

#[tokio::test]
async fn an_upgraded_transport_validates_welcome_before_sending_native_requests() {
    use futures_util::{SinkExt, StreamExt};
    use tokio::io::duplex;

    let id = "11111111-1111-4111-8111-111111111111";
    for (welcome, valid) in [
        (json!({"event":"welcome","connection_id":id}), true),
        (json!({"event":"welcome","connection_id":"invalid"}), false),
        (
            json!({"event":"welcome","connection_id":"00000000-0000-0000-0000-000000000000"}),
            false,
        ),
        (
            json!({"event":"welcome","connection_id":"AAAAAAAA-AAAA-4AAA-8AAA-AAAAAAAAAAAA"}),
            false,
        ),
        (
            json!({"event":"welcome","connection_id":id,"machine_id":id}),
            false,
        ),
    ] {
        let (client, server) = duplex(4096);
        let peer = tokio::spawn(async move {
            let mut socket = WebSocketStream::from_raw_socket(server, Role::Server, None).await;
            socket
                .send(Message::Text(welcome.to_string().into()))
                .await
                .unwrap();
            let request = socket.next().await;
            if !valid {
                assert!(request.is_none_or(|frame| !matches!(frame, Ok(Message::Text(_)))));
                return;
            }
            let text = request.unwrap().unwrap().into_text().unwrap();
            let request: Value = serde_json::from_str(&text).unwrap();
            assert_eq!(
                request,
                json!({"id":1,"method":"work_import_finish","params":{"id":id}})
            );
            let response = json!({"id":1,"result":{"directory":"verified"}});
            socket
                .send(Message::Text(response.to_string().into()))
                .await
                .unwrap();
        });
        let received = Socket::from_upgraded(client, Instant::now() + Duration::from_secs(2)).await;
        if valid {
            assert_eq!(received.as_ref().unwrap().connection_id().to_string(), id);
            assert_eq!(
                received
                    .unwrap()
                    .call(
                        Method::ImportFinish,
                        json!({"id":id}),
                        Instant::now() + Duration::from_secs(2)
                    )
                    .await
                    .unwrap(),
                json!({"directory":"verified"})
            );
        } else {
            assert!(matches!(received, Err(CallError::InvalidReply)));
        }
        peer.await.unwrap();
    }
}

#[tokio::test]
async fn worktree_notice_sends_only_an_explicit_selection_and_reads_the_recorded_child() {
    use crate::agent_fork::{self, Location, NoticeStage, worktree};
    use uuid::Uuid;

    let (client, server) = tokio::io::duplex(4096);
    let id = Uuid::from_u128;
    let source = Location::new(id(1), id(2), id(3)).unwrap();
    let child = Location::new(id(4), id(5), id(6)).unwrap();
    let operation = id(7);
    let preview_id = id(8);
    let path = "/state/worktrees/repo/branch";
    let revision = "A".repeat(43);
    let branch = "branch";
    let peer = tokio::spawn(async move {
        let mut socket = WebSocketStream::from_raw_socket(server, Role::Server, None).await;
        socket
            .send(Message::Text(
                json!({"event":"welcome","connection_id":id(10)})
                    .to_string()
                    .into(),
            ))
            .await
            .unwrap();
        let mut request_id = 1;
        for first_notice in [false, true] {
            let request = socket.next().await.unwrap().unwrap().into_text().unwrap();
            assert_eq!(
                serde_json::from_str::<Value>(&request).unwrap(),
                json!({
                    "id":request_id,"method":"agent_fork_worktree_preview","params":{
                        "workspace_id":source.workspace_id,"pane_id":source.pane_id,"run_id":source.run_id,"branch":branch,
                    },
                })
            );
            let preview = json!({"id":request_id,"result":{
                "status":"available","session_head":"1234abcd","preview_id":preview_id,
                "git":{"repo_root":"/repo","repo_name":"repo","suggested_branch":branch,"branch_exists":false,
                     "target_path":path,"target_occupied":false,"dirty_count":null,"checkout_revision":revision},
            }});
            socket
                .send(Message::Text(preview.to_string().into()))
                .await
                .unwrap();
            request_id += 1;

            let request = socket.next().await.unwrap().unwrap().into_text().unwrap();
            let mut params = json!({"workspace_id":source.workspace_id,"pane_id":source.pane_id,"run_id":source.run_id,
                "branch":branch,"preview_id":preview_id,"checkout_revision":revision});
            if first_notice {
                params["first_notice"] = json!(true);
            }
            assert_eq!(
                serde_json::from_str::<Value>(&request).unwrap(),
                json!({
                    "id":request_id,"method":"agent_fork_worktree_start","params":params,
                })
            );
            let created = json!({"id":request_id,"result":{
                "status":"checkout_created","operation_id":operation,"worktree_path":path,
                "fork":{"status":"launched","operation_id":operation,"child":child},
            }});
            socket
                .send(Message::Text(created.to_string().into()))
                .await
                .unwrap();
            request_id += 1;
        }
        let request = socket.next().await.unwrap().unwrap().into_text().unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&request).unwrap(),
            json!({
                "id":request_id,"method":"agent_fork_notice_status","params":{"operation_id":operation,
                    "workspace_id":child.workspace_id,"pane_id":child.pane_id,"run_id":child.run_id},
            })
        );
        let notice = json!({"id":request_id,"result":{"status":"sent","operation_id":operation,"child":child}});
        socket
            .send(Message::Text(notice.to_string().into()))
            .await
            .unwrap();
    });
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut socket = Socket::from_upgraded(client, deadline).await.unwrap();
    for first_notice in [false, true] {
        let worktree::Preview::Available { git, .. } =
            worktree::preview(&mut socket, source, branch, deadline)
                .await
                .unwrap()
        else {
            panic!("expected worktree preview");
        };
        let options = worktree::StartOptions {
            first_notice,
            send_by: deadline,
            reply_by: deadline,
        };
        assert!(matches!(
            worktree::start(&mut socket, source, branch, preview_id, git, options)
                .await
                .unwrap(),
            worktree::Receipt::CheckoutCreated { .. }
        ));
    }
    assert_eq!(
        agent_fork::notice_status(&mut socket, operation, child, deadline)
            .await
            .unwrap()
            .status,
        NoticeStage::Sent
    );
    peer.await.unwrap();
}

#[tokio::test]
async fn graph_reads_share_a_socket_and_accept_bounded_results_beyond_default_nodes() {
    let (client, server) = tokio::io::duplex(4096);
    let welcome = json!({
        "event":"welcome",
        "connection_id":"11111111-1111-4111-8111-111111111111"
    });
    let responses = json!({"rows": vec![json!({"key": "v"}); DEFAULT_NODES]});
    let expected = responses.clone();
    let peer = tokio::spawn(async move {
        let mut socket = WebSocketStream::from_raw_socket(server, Role::Server, None).await;
        socket
            .send(Message::Text(welcome.to_string().into()))
            .await
            .unwrap();
        for (id, method, params) in [
            (1, "graph_links_get", Value::Null),
            (2, "graph_read", Value::Null),
            (3, "graph_history", json!({"limit":1})),
        ] {
            let request = socket.next().await.unwrap().unwrap().into_text().unwrap();
            assert_eq!(
                serde_json::from_str::<Value>(&request).unwrap(),
                json!({"id":id, "method":method, "params":params})
            );
            socket
                .send(Message::Text(
                    json!({"id":id,"result":responses}).to_string().into(),
                ))
                .await
                .unwrap();
        }
        let request = socket.next().await.unwrap().unwrap().into_text().unwrap();
        assert_eq!(serde_json::from_str::<Value>(&request).unwrap()["id"], 4);
        socket.close(None).await.unwrap();
    });
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut socket = Socket::from_upgraded(client, deadline).await.unwrap();
    for (method, params) in [
        (Method::GraphLinksGet, Value::Null),
        (Method::GraphRead, Value::Null),
        (Method::GraphHistory, json!({"limit":1})),
    ] {
        assert_eq!(method.wire().1, SMALL_REQUEST_BYTES);
        assert_eq!(method.wire().2, MESSAGE_BYTES);
        assert_eq!(
            socket.call(method, params, deadline).await.unwrap(),
            expected
        );
    }
    assert_eq!(
        socket.call(Method::GraphRead, Value::Null, deadline).await,
        Err(CallError::Transport)
    );
    peer.await.unwrap();
}

#[tokio::test]
async fn guarded_resume_observes_queued_state_before_one_shot_send() {
    let (client, server) = tokio::io::duplex(16384);
    let (ready_tx, ready_rx) = tokio::sync::oneshot::channel();
    let server = tokio::spawn(async move {
        let mut ws = WebSocketStream::from_raw_socket(server, Role::Server, None).await;
        ws.send(Message::Text(
            json!({"event":"welcome","connection_id":"11111111-1111-4111-8111-111111111111"})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
        let state = sodashitsu_domain::SessionDocument::empty(1);
        ws.send(Message::Text(
            json!({"event":"state_changed","state":state})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
        ready_tx.send(()).unwrap();
        tokio::time::timeout(Duration::from_millis(150), ws.next())
            .await
            .is_err()
    });
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut socket = Socket::from_upgraded(client, deadline).await.unwrap();
    ready_rx.await.unwrap();
    let invalid = std::sync::atomic::AtomicBool::new(false);
    let result = socket
        .call_with_start_guarded(
            Method::AgentResume,
            json!({}),
            deadline,
            deadline,
            &mut |_| invalid.store(true, std::sync::atomic::Ordering::SeqCst),
            &mut || !invalid.load(std::sync::atomic::Ordering::SeqCst),
        )
        .await;
    assert_eq!(result, Err(CallError::Unsent));
    assert!(invalid.load(std::sync::atomic::Ordering::SeqCst));
    assert!(server.await.unwrap(), "guarded RPC must not send a frame");
}

#[tokio::test]
async fn state_event_is_observed_during_reply_and_idle_monitor_can_be_cancelled() {
    let (client, server) = tokio::io::duplex(16384);
    let server = tokio::spawn(async move {
        let mut ws = WebSocketStream::from_raw_socket(server, Role::Server, None).await;
        ws.send(Message::Text(
            json!({"event":"welcome","connection_id":"11111111-1111-4111-8111-111111111111"})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
        let _ = ws.next().await.unwrap().unwrap();
        let state = sodashitsu_domain::SessionDocument::empty(1);
        ws.send(Message::Text(
            json!({"event":"state_changed","state":state})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
        ws.send(Message::Text(
            json!({"id":1,"result":{"sessions":[],"partial":false}})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
        let _ = ws.next().await;
    });
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut socket = Socket::from_upgraded(client, deadline).await.unwrap();
    let count = std::sync::atomic::AtomicUsize::new(0);
    let result = socket
        .call_with_start_observe(
            Method::AgentSessions,
            json!({}),
            deadline,
            deadline,
            &mut |_| {
                count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            },
        )
        .await;
    assert!(result.unwrap().is_some());
    assert_eq!(count.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert!(
        tokio::time::timeout(Duration::from_millis(20), socket.next_state())
            .await
            .is_err()
    );
    assert!(socket.check_before_send().is_ok());
    drop(socket);
    server.await.unwrap();
}
