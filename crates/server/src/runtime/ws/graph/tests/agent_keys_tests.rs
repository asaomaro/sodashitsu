use super::*;
use sodashitsu_agent_observation::{Evidence, Reply as AgentObservation};
use sodashitsu_protocol::agent_keys::{self, Outcome, Reply as Receipt, Target};

async fn current_agent(
    fixture: &AgentHttpFixture,
    workspace: Uuid,
    pane: Uuid,
    run: Uuid,
    evidence: Evidence,
) -> Target {
    let observed = timeout(WAIT, async {
        loop {
            let observed = fixture
                .client
                .post(format!("{}/api/v1/agents/observe", fixture.server.url()))
                .header("cookie", &fixture.cookie)
                .json(&json!({"workspace_id":workspace,"pane_id":pane,"run_id":run}))
                .send()
                .await
                .unwrap();
            if observed.status() == 200
                && let Ok(observed) = AgentObservation::parse(&observed.bytes().await.unwrap())
                && let Some(agent) = observed
                    .agent()
                    .filter(|agent| agent.evidence() == evidence)
            {
                break agent;
            }
            tokio::time::sleep(Duration::from_millis(120)).await;
        }
    })
    .await
    .unwrap();
    Target::new(workspace, pane, run, observed.id()).unwrap()
}

async fn start_key_agent(
    fixture: &AgentHttpFixture,
    socket: &mut Socket,
    folder: &str,
) -> (Target, std::path::PathBuf, std::path::PathBuf) {
    let (launch, captured, mode) =
        crate::runtime::test_graph_pty::recording_key_agent(&fixture.root.join(folder));
    let (pane, run) = graph_web_start_pane(fixture, socket, launch).await;
    let graph = rpc(socket, 11, None).await;
    let workspaces = graph["result"]["workspaces"].as_array().unwrap();
    let workspace = workspaces
        .iter()
        .find(|workspace| workspace["tabs"][0]["panes"][0]["pane_id"] == json!(pane))
        .unwrap();
    let workspace = serde_json::from_value(workspace["workspace_id"].clone()).unwrap();
    let target = current_agent(fixture, workspace, pane, run, Evidence::ScreenIdle).await;
    (target, captured, mode)
}

fn key_params(target: Target, keys: &[&str]) -> Value {
    target.parameters(
        &keys
            .iter()
            .map(|key| (*key).into())
            .collect::<Vec<String>>(),
    )
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn agent_keys_write_the_whole_sequence_for_the_current_actor_and_terminal_modes() {
    let fixture = AgentHttpFixture::new().await;
    let (mut control, connection) = connected(&fixture).await;
    let (target, captured, mode) = start_key_agent(&fixture, &mut control, "valid-keys").await;
    let (mut editor, _) = connected(&fixture).await;
    let method = agent_keys::METHOD;
    let invalid = request(
        &mut editor,
        12,
        method,
        Some(key_params(target, &["enter", "hyper+up"])),
    )
    .await;
    assert_eq!(invalid["error"]["code"], "invalid_request");
    let stale = Target {
        agent_id: Uuid::new_v4(),
        ..target
    };
    let rejected = request(&mut editor, 13, method, Some(key_params(stale, &["enter"]))).await;
    assert_eq!(rejected["error"]["code"], "run_changed");
    assert!(std::fs::read(&captured).unwrap().is_empty());

    let standard = b"\x1b\x1b[A\x03";
    let result = request(
        &mut editor,
        14,
        method,
        Some(key_params(target, &["esc", "up", "C-c"])),
    )
    .await;
    assert_eq!(
        Receipt::outcome(&result["result"], target, standard.len()),
        Some(Outcome::Written {
            bytes: standard.len()
        }),
        "{result}"
    );
    wait_for_graph_bytes(&captured, standard).await;

    std::fs::write(&mode, b"switch").unwrap();
    let blocked = current_agent(
        &fixture,
        target.workspace_id,
        target.pane_id,
        target.run_id,
        Evidence::ScreenBlocked,
    )
    .await;
    assert_eq!(blocked, target);
    let application = b"\x1bOAy\r";
    let result = request(
        &mut editor,
        15,
        method,
        Some(key_params(blocked, &["up", "y", "enter"])),
    )
    .await;
    assert_eq!(
        Receipt::outcome(&result["result"], target, application.len()),
        Some(Outcome::Written {
            bytes: application.len()
        }),
        "{result}"
    );
    let all = [standard.as_slice(), application.as_slice()].concat();
    wait_for_graph_bytes(&captured, &all).await;
    graph_screen_input(&mut control, target.pane_id, target.run_id, "direct").await;
    let all = [all.as_slice(), b"direct"].concat();
    wait_for_graph_bytes(&captured, &all).await;

    std::fs::write(mode.with_file_name("replacement").join("go"), b"exec").unwrap();
    let replacement = timeout(WAIT, async {
        loop {
            let actor = current_agent(
                &fixture,
                target.workspace_id,
                target.pane_id,
                target.run_id,
                Evidence::ScreenBlocked,
            )
            .await;
            if actor != target {
                break actor;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .unwrap();
    let retired = request(
        &mut editor,
        30,
        method,
        Some(key_params(target, &["enter"])),
    )
    .await;
    assert_eq!(retired["error"]["code"], "run_changed", "{retired}");
    assert_eq!(std::fs::read(&captured).unwrap(), all);
    let current = request(
        &mut editor,
        31,
        method,
        Some(key_params(replacement, &["b"])),
    )
    .await;
    assert_eq!(
        Receipt::outcome(&current["result"], replacement, 1),
        Some(Outcome::Written { bytes: 1 }),
        "{current}"
    );
    let all = [all.as_slice(), b"b"].concat();
    wait_for_graph_bytes(&captured, &all).await;

    assert!(rpc(&mut editor, 16, None).await["result"]["workspaces"].is_array());
    assert!(matches!(socket(&fixture, false).await,
        Err(tokio_tungstenite::tungstenite::Error::Http(response)) if response.status() == 401
    ));
    let stopped = fixture
        .client
        .post(format!(
            "{}/api/v1/panes/{}/stop",
            fixture.server.url(),
            target.pane_id
        ))
        .header("cookie", &fixture.cookie)
        .header("soda-connection-id", connection.to_string())
        .header("soda-run-id", target.run_id.to_string())
        .send()
        .await
        .unwrap();
    assert_eq!(stopped.status(), 200);
    let rejected = request(
        &mut editor,
        17,
        method,
        Some(key_params(target, &["enter"])),
    )
    .await;
    assert_eq!(rejected["error"]["code"], "run_changed", "{rejected}");
    assert_eq!(std::fs::read(&captured).unwrap(), all);
    drop((control, editor));
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn agent_keys_revoke_the_physical_input_after_logout_during_image_check() {
    let fixture = AgentHttpFixture::new().await;
    let (mut editor, _) = connected(&fixture).await;
    let (target, captured, _) = start_key_agent(&fixture, &mut editor, "logout-keys").await;
    let (preparing, release) = fixture
        .server
        .shared
        .agents
        .pause_next_image_check_for_test();
    send(
        &mut editor,
        json!({"id":21,"method":agent_keys::METHOD,"params":key_params(target,&["y","enter"])}),
    )
    .await;
    preparing.entered().await;
    let logout = fixture
        .client
        .post(format!("{}/api/v1/logout", fixture.server.url()))
        .header("cookie", &fixture.cookie)
        .send()
        .await;
    release.send(()).unwrap();
    assert_eq!(logout.unwrap().status(), 200);
    timeout(WAIT, async {
        while let Some(Ok(frame)) = editor.next().await {
            if let Message::Text(text) = frame {
                let packet: Value = serde_json::from_str(&text).unwrap();
                assert_ne!(packet["id"], 21, "{packet}");
            }
        }
    })
    .await
    .unwrap();
    assert!(std::fs::read(captured).unwrap().is_empty());
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn agent_keys_timeouts_do_not_write_or_release_the_next_pending_request() {
    let fixture = AgentHttpFixture::new().await;
    let (mut editor, _) = connected(&fixture).await;
    let (first, first_bytes, _) = start_key_agent(&fixture, &mut editor, "timed-out-keys").await;
    let (second, second_bytes, _) = start_key_agent(&fixture, &mut editor, "current-keys").await;
    let method = agent_keys::METHOD;
    let canceled = fixture.server.shared.agents.pause_next_adoption_for_test();
    send(
        &mut editor,
        json!({"id":21,"method":method,"params":key_params(first,&["o","enter"])}),
    )
    .await;
    canceled.entered().await;
    assert!(rpc(&mut editor, 22, None).await["result"]["workspaces"].is_array());
    let busy = request(
        &mut editor,
        23,
        method,
        Some(key_params(second, &["enter"])),
    )
    .await;
    assert_eq!(busy["error"]["code"], "capacity");
    assert_eq!(reply(&mut editor, 21).await["error"]["code"], "run_changed");

    let pending = fixture.server.shared.agents.pause_next_adoption_for_test();
    send(
        &mut editor,
        json!({"id":24,"method":method,"params":key_params(second,&["n","enter"])}),
    )
    .await;
    pending.entered().await;
    canceled.release();
    assert!(rpc(&mut editor, 25, None).await["result"]["workspaces"].is_array());
    let still_busy = request(&mut editor, 26, method, Some(key_params(first, &["enter"]))).await;
    assert_eq!(still_busy["error"]["code"], "capacity");
    pending.release();
    let expected = b"n\r";
    let result = reply(&mut editor, 24).await;
    assert_eq!(
        Receipt::outcome(&result["result"], second, expected.len()),
        Some(Outcome::Written {
            bytes: expected.len()
        }),
        "{result}"
    );
    wait_for_graph_bytes(&second_bytes, expected).await;
    assert_eq!(std::fs::read(&first_bytes).unwrap(), b"");

    let first = current_agent(
        &fixture,
        first.workspace_id,
        first.pane_id,
        first.run_id,
        Evidence::ScreenIdle,
    )
    .await;
    let closed = fixture.server.shared.agents.pause_next_adoption_for_test();
    send(
        &mut editor,
        json!({"id":27,"method":method,"params":key_params(first,&["c","enter"])}),
    )
    .await;
    closed.entered().await;
    editor.close(None).await.unwrap();
    while let Some(Ok(_)) = timeout(WAIT, editor.next()).await.unwrap() {}
    closed.release();
    let (mut fresh, _) = connected(&fixture).await;
    let first = current_agent(
        &fixture,
        first.workspace_id,
        first.pane_id,
        first.run_id,
        Evidence::ScreenIdle,
    )
    .await;
    let current = request(
        &mut fresh,
        28,
        method,
        Some(key_params(first, &["f", "enter"])),
    )
    .await;
    assert_eq!(
        Receipt::outcome(&current["result"], first, 2),
        Some(Outcome::Written { bytes: 2 }),
        "{current}"
    );
    wait_for_graph_bytes(&first_bytes, b"f\r").await;
    drop(fresh);
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn agent_prompt_rejects_bad_text_and_changed_actor_before_input() {
    let fixture = AgentHttpFixture::new().await;
    let (mut control, _connection) = connected(&fixture).await;
    let (target, captured, _) = start_key_agent(&fixture, &mut control, "prompt-reject").await;
    let (mut editor, _) = connected(&fixture).await;
    let params = |id, text: &str| json!({"workspace_id":target.workspace_id,"pane_id":target.pane_id,"run_id":target.run_id,"agent_id":id,"text":text});
    let invalid = request(
        &mut editor,
        60,
        "agent_prompt",
        Some(params(target.agent_id, "bad\u{1b}")),
    )
    .await;
    assert_eq!(invalid["error"]["code"], "invalid_request");
    let changed = request(
        &mut editor,
        61,
        "agent_prompt",
        Some(params(Uuid::new_v4(), "hello")),
    )
    .await;
    assert_eq!(changed["error"]["code"], "run_changed", "{changed}");
    assert!(std::fs::read(&captured).unwrap().is_empty());
    let accepted = request(
        &mut editor,
        62,
        "agent_prompt",
        Some(params(target.agent_id, "hello")),
    )
    .await;
    let receipt =
        sodashitsu_protocol::agent_prompt::Reply::parse(&accepted["result"], target, "hello")
            .expect("valid prompt receipt");
    assert_eq!(receipt.expected_bytes, Some(18));
    assert_eq!(receipt.write, Outcome::Written { bytes: 18 });
    wait_for_graph_bytes(&captured, b"\x1b[200~hello\x1b[201~\r").await;
    drop(editor);
    drop(control);
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn agent_names_set_resolve_conflict_and_same_image_after_expiry() {
    use sodashitsu_protocol::agent_names::{
        AgentName, ResolveReply, ResolveRequest, SetReply, SetRequest,
    };
    let fixture = AgentHttpFixture::new().await;
    let (mut control, _) = connected(&fixture).await;
    let (first, _, _) = start_key_agent(&fixture, &mut control, "named-first").await;
    let (second, _, _) = start_key_agent(&fixture, &mut control, "named-second").await;
    let name = AgentName::parse("worker").unwrap();
    let set = SetRequest {
        target: first,
        name: Some(name),
    };
    let result = request(&mut control, 71, "agent_name_set", Some(set.parameters())).await;
    let set_reply = SetReply::parse(&result["result"], first).expect("name assignment");
    assert!(set_reply.changed);
    let duplicate = request(
        &mut control,
        72,
        "agent_name_set",
        Some(
            SetRequest {
                target: second,
                name: Some(name),
            }
            .parameters(),
        ),
    )
    .await;
    assert_eq!(
        duplicate["error"]["code"], "agent_name_conflict",
        "{duplicate}"
    );
    let same = request(&mut control, 73, "agent_name_set", Some(set.parameters())).await;
    assert!(!SetReply::parse(&same["result"], first).unwrap().changed);
    tokio::time::sleep(Duration::from_millis(5200)).await;
    // The regular Web graph uses arrangement_get, rather than screen_read.
    let graph = request(&mut control, 78, "graph_arrangement_get", None).await;
    let named = graph["result"]["workspaces"]
        .as_array()
        .expect("graph workspaces")
        .iter()
        .flat_map(|w| w["tabs"].as_array().unwrap())
        .flat_map(|t| t["panes"].as_array().unwrap())
        .find(|p| p["pane_id"] == json!(first.pane_id))
        .expect("named pane");
    assert_eq!(named["named_agent"]["name"], "worker", "{graph}");
    let resolved = request(
        &mut control,
        74,
        "agent_name_resolve",
        Some(ResolveRequest { name }.parameters()),
    )
    .await;
    let resolved = ResolveReply::parse(&resolved["result"], name).expect("same image after expiry");
    assert_eq!(resolved.target.pane_id, first.pane_id);
    assert_ne!(resolved.target.agent_id, first.agent_id);
    let stale = request(
        &mut control,
        75,
        "agent_name_set",
        Some(
            SetRequest {
                target: first,
                name: None,
            }
            .parameters(),
        ),
    )
    .await;
    assert_eq!(stale["error"]["code"], "run_changed", "{stale}");
    let cleared = request(
        &mut control,
        76,
        "agent_name_set",
        Some(
            SetRequest {
                target: resolved.target,
                name: None,
            }
            .parameters(),
        ),
    )
    .await;
    assert!(
        SetReply::parse(&cleared["result"], resolved.target)
            .unwrap()
            .changed
    );
    let absent = request(
        &mut control,
        77,
        "agent_name_resolve",
        Some(ResolveRequest { name }.parameters()),
    )
    .await;
    assert_eq!(absent["error"]["code"], "agent_name_not_found", "{absent}");
    fixture.finish().await;
}
