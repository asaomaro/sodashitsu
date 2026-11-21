use super::{super::resume_ws as resume, *};
use sodashitsu_agent_usage::Sources;
use std::path::Path;

const INSTALL: &str = "work_import_install";

fn engine_home(f: &AgentHttpFixture) -> PathBuf {
    let home = f.root.join("engine home");
    fs::create_dir(&home).unwrap();
    f.server
        .shared
        .agent_usage
        .fixture_sources(Sources::new(Some(home.clone()), None, None));
    home
}

async fn receipt(ws: &mut Socket, request: Value, engine: &str, record: &[u8]) -> (Value, String) {
    let (id, directory) = begin(ws, request.clone()).await;
    push(ws, &id, engine, record).await;
    assert_eq!(
        ws.call(FINISH, Some(json!({"id":id}))).await["result"]["directory"],
        directory
    );
    let mut request = request;
    request["receipt_id"] = id;
    (request, directory)
}

fn read_receipt(project: &Path, directory: &str) -> Vec<u8> {
    fs::read(project.join(directory).join("transcript.jsonl")).unwrap()
}

fn configure_project(f: &AgentHttpFixture, path: &Path) {
    let shared = &f.server.shared;
    let source = shared.panes.source();
    let previous = source.current().unwrap();
    let mut next = previous.snapshot().clone();
    next.workspaces[0].project_dir = Some(path.to_str().unwrap().to_owned());
    source
        .publish_fixture(
            &previous,
            Arc::new(sodashitsu_domain::SessionDocument::new(next).unwrap()),
            &shared.clients,
        )
        .unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ws_registers_history_without_starting_a_run_and_resume_uses_its_own_real_pty() {
    let f = AgentHttpFixture::with_spaced_project().await;
    let home = engine_home(&f);
    let folder = f.root.join("project with spaces");
    let project = folder.to_str().unwrap();
    let mut ws = Socket::open(&f, &f.cookie).await;
    for engine in ["claude", "codex"] {
        let record = transcript(engine);
        let mut request = params(&f, engine, &record);
        request["expected_folder"] = json!(project);
        let (request, directory) = receipt(&mut ws, request, engine, &record).await;
        let mut wrong = request.clone();
        wrong["meta"]["sha256"] = json!(Version::of(b"different transcript"));
        failed(ws.call(INSTALL, Some(wrong)).await, "invalid_request");
        let mut missing = request.clone();
        missing["receipt_id"] = json!(sodashitsu_domain::new_id().unwrap());
        failed(ws.call(INSTALL, Some(missing)).await, "agent_not_found");
        let marker = resume::cli(&f, engine, true);
        let before = resume::pane_ids(&f).await;
        let reply = ws.call(INSTALL, Some(request.clone())).await;
        let value = &reply["result"];
        assert_eq!(value["directory"], directory, "{reply}");
        assert_eq!(value["status"], "installed", "{reply}");
        let path = Path::new(value["native_path"].as_str().unwrap());
        assert!(path.starts_with(&home));
        let native = fs::read_to_string(path).unwrap();
        let line: Value = serde_json::from_str(native.lines().next().unwrap()).unwrap();
        let args = value["resume_argv"].as_array().unwrap();
        if engine == "claude" {
            assert_eq!(line["cwd"], project);
            assert_eq!(
                args[..3],
                [json!("claude"), json!("--resume"), json!(SESSION)]
            );
        } else {
            assert_eq!(line["payload"]["cwd"], project);
            assert_eq!(
                args[..5],
                [
                    json!("codex"),
                    json!("resume"),
                    json!(SESSION),
                    json!("-C"),
                    json!(project)
                ]
            );
        }
        let prompt = args.last().unwrap().as_str().unwrap();
        assert!(prompt.contains(&format!("{project}/{directory}/SODASHITSU-HANDOFF.md")));
        assert_eq!(read_receipt(&folder, &directory), record);
        assert_eq!(resume::pane_ids(&f).await, before);
        assert!(!marker.exists());
        let listed = ws
            .call("agent_sessions", Some(json!({"kind":engine})))
            .await;
        assert_eq!(
            listed["result"]["sessions"][0]["session_id"], SESSION,
            "{engine} {path:?} {listed}"
        );
        let started = ws
            .call(
                "agent_resume",
                Some(
                    json!({"workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run,
                    "kind":engine,"session_id":SESSION}),
                ),
            )
            .await;
        let pane = started["result"]["pane_id"].as_str().unwrap();
        let run = started["result"]["run_id"].as_str().unwrap();
        let expected = if engine == "claude" {
            vec!["--resume", SESSION]
        } else {
            vec!["resume", SESSION, "--cd", project]
        };
        let argv = resume::observed(&marker, 3 + expected.len()).await;
        assert_eq!(argv[..3], [project, pane, run]);
        assert_eq!(argv[3..], expected);
        assert_eq!(resume::status(&f, pane).await["run_id"], run);
        let duplicate = ws.call(INSTALL, Some(request)).await;
        assert_eq!(
            duplicate["result"],
            json!({"directory":directory,"status":"existing",
            "native_path":null,"resume_argv":null})
        );
        assert_eq!(fs::read_to_string(path).unwrap(), native);
    }
    assert_eq!(
        resume::status(&f, &f.pane.to_string()).await["run_id"],
        f.run.to_string()
    );
    ws.close().await;
    f.finish().await;
}

fn other_project(f: &AgentHttpFixture) -> (uuid::Uuid, PathBuf) {
    let folder = f.root.join("second project");
    fs::create_dir(&folder).unwrap();
    let cwd = folder.to_str().unwrap().to_owned();
    let mut workspace =
        sodashitsu_domain::Workspace::single(cwd.clone(), "/bin/cat".into()).unwrap();
    workspace.project_dir = Some(cwd);
    let id = workspace.id;
    let shared = &f.server.shared;
    let source = shared.panes.source();
    let old = source.current().unwrap();
    let mut next = old.snapshot().clone();
    next.workspaces.push(workspace);
    source
        .publish_fixture(
            &old,
            Arc::new(sodashitsu_domain::SessionDocument::new(next).unwrap()),
            &shared.clients,
        )
        .unwrap();
    (id, folder)
}

fn histories(path: &Path) -> usize {
    fs::read_dir(path)
        .unwrap()
        .map(|entry| {
            let entry = entry.unwrap();
            if entry.file_type().unwrap().is_dir() {
                histories(&entry.path())
            } else {
                usize::from(entry.file_name().to_string_lossy().ends_with(SESSION_FILE))
            }
        })
        .sum()
}

const SESSION_FILE: &str = "11111111-1111-4111-8111-111111111111.jsonl";

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn installation_retains_the_archive_when_the_codex_header_cannot_fit_history() {
    let f = AgentHttpFixture::with_nested_project().await;
    let home = engine_home(&f);
    let mut ws = Socket::open(&f, &f.cookie).await;
    let base = format!(
        "{{\"type\":\"session_meta\",\"payload\":{{\"id\":\"{SESSION}\",\"cwd\":\"/a\",\"extra\":\"\"}}}}\n"
    );
    let extra = "x".repeat(CHUNK_BYTES - base.len());
    let record = base.replace("\"extra\":\"\"", &format!("\"extra\":\"{extra}\""));
    assert_eq!(record.len(), CHUNK_BYTES);
    assert!(sodashitsu_agent_usage::codex_session_matches(
        record.as_bytes(),
        SESSION
    ));
    let record = record.as_bytes();
    let (request, directory) = receipt(&mut ws, params(&f, "codex", record), "codex", record).await;
    let outcome = ws.call(INSTALL, Some(request)).await;
    assert_eq!(
        outcome["result"],
        json!({"directory":directory,"status":"unavailable","native_path":null,"resume_argv":null})
    );
    assert_eq!(histories(&home), 0);
    assert_eq!(read_receipt(&f.root.join("project"), &directory), record);
    ws.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn installation_rejects_links_in_the_configured_project_path() {
    for intermediate in [false, true] {
        let f = AgentHttpFixture::with_nested_project().await;
        let home = engine_home(&f);
        let real = f.root.join("project");
        let mut ws = Socket::open(&f, &f.cookie).await;
        let record = transcript("claude");
        let (mut request, directory) =
            receipt(&mut ws, params(&f, "claude", &record), "claude", &record).await;
        let link = f.root.join("project-port");
        let configured = if intermediate {
            std::os::unix::fs::symlink(&f.root, &link).unwrap();
            link.join("project")
        } else {
            std::os::unix::fs::symlink(&real, &link).unwrap();
            link
        };
        assert_eq!(read_receipt(&configured, &directory), record);
        configure_project(&f, &configured);
        request["expected_folder"] = json!(configured);
        failed(ws.call(INSTALL, Some(request)).await, "agent_not_found");
        assert_eq!(histories(&home), 0);
        assert_eq!(read_receipt(&real, &directory), record);
        ws.close().await;
        f.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn installation_preserves_configured_parent_components_without_skipping_links() {
    for link in [false, true] {
        let f = AgentHttpFixture::with_nested_project().await;
        let home = engine_home(&f);
        let checkpoint = f.root.join("checkout");
        fs::create_dir(&checkpoint).unwrap();
        let from = if link {
            let alias = f.root.join("alias");
            std::os::unix::fs::symlink(&checkpoint, &alias).unwrap();
            alias
        } else {
            checkpoint
        };
        let configured = from.join("../project");
        configure_project(&f, &configured);
        let record = transcript("codex");
        let mut request = params(&f, "codex", &record);
        request["expected_folder"] = json!(configured);
        let mut ws = Socket::open(&f, &f.cookie).await;
        let (request, directory) = receipt(&mut ws, request, "codex", &record).await;
        let outcome = ws.call(INSTALL, Some(request)).await;
        if link {
            failed(outcome, "agent_not_found");
        } else {
            assert_eq!(outcome["result"]["status"], "installed", "{outcome}");
            let listed = ws
                .call("agent_sessions", Some(json!({"kind":"codex"})))
                .await;
            assert_eq!(
                listed["result"]["sessions"][0]["cwd"],
                json!(configured),
                "{listed}"
            );
        }
        assert_eq!(histories(&home), usize::from(!link));
        assert_eq!(read_receipt(&configured, &directory), record);
        ws.close().await;
        f.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn installation_invalidates_a_catalogue_rebuild_that_missed_the_new_entry() {
    let f = AgentHttpFixture::with_nested_project().await;
    engine_home(&f);
    let mut reader = Socket::open(&f, &f.cookie).await;
    let mut writer = Socket::open(&f, &f.cookie).await;
    let claude = transcript("claude");
    let codex = transcript("codex");
    let (first, _) = receipt(
        &mut writer,
        params(&f, "claude", &claude),
        "claude",
        &claude,
    )
    .await;
    let (second, _) = receipt(&mut writer, params(&f, "codex", &codex), "codex", &codex).await;
    assert_eq!(
        writer.call(INSTALL, Some(first)).await["result"]["status"],
        "installed"
    );
    let (entered, arrive) = tokio::sync::oneshot::channel();
    let (release, resume) = tokio::sync::oneshot::channel();
    f.server
        .shared
        .agent_usage
        .sources()
        .after_catalogue_open_for_test(move |_| {
            entered.send(()).unwrap();
            resume.blocking_recv().unwrap();
        });
    let pending = reader
        .send_call("agent_sessions", Some(json!({"kind":"codex"})))
        .await;
    timeout(WAIT, arrive).await.unwrap().unwrap();
    let outcome = writer.call(INSTALL, Some(second)).await;
    release.send(()).unwrap();
    assert_eq!(outcome["result"]["status"], "installed", "{outcome}");
    failed(reader.reply(pending).await, "capacity");
    let fresh = reader
        .call("agent_sessions", Some(json!({"kind":"codex"})))
        .await;
    assert_eq!(
        fresh["result"]["sessions"][0]["session_id"], SESSION,
        "{fresh}"
    );
    reader.close().await;
    writer.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn closing_before_and_after_placement_keeps_the_slots_until_actual_io_settles() {
    for placed in [false, true] {
        let f = AgentHttpFixture::with_nested_project().await;
        let home = engine_home(&f);
        let (workspace, folder) = other_project(&f);
        let other_cookie = another_cookie(&f).await;
        let mut first = Socket::open(&f, &f.cookie).await;
        let mut second = Socket::open(&f, &other_cookie).await;
        let record = transcript("claude");
        let original = params(&f, "claude", &record);
        let mut competing = original.clone();
        competing["workspace_id"] = json!(workspace);
        competing["expected_folder"] = json!(folder);
        let (original, received) = receipt(&mut first, original, "claude", &record).await;
        let (competing, other_received) = receipt(&mut second, competing, "claude", &record).await;
        let broker = &f.server.shared.work_transfer;
        let (entered, release) = broker.pause_install_for_test(placed);
        let id = first.send_call(INSTALL, Some(original)).await;
        timeout(WAIT, entered).await.unwrap().unwrap();
        assert_eq!(histories(&home), usize::from(placed));
        logout(&f, &f.cookie).await;
        first.closed_without_reply(id).await;
        assert_eq!(broker.available_for_test(), 3);
        failed(
            second.call(INSTALL, Some(competing.clone())).await,
            "capacity",
        );
        assert_eq!(broker.available_for_test(), 3);
        release.send(()).unwrap();
        timeout(WAIT, async {
            while broker.available_for_test() != 4 {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        assert_eq!(histories(&home), usize::from(placed));
        let next = second.call(INSTALL, Some(competing)).await;
        assert_eq!(
            next["result"]["status"],
            if placed { "existing" } else { "installed" },
            "{next}"
        );
        assert_eq!(histories(&home), 1);
        assert_eq!(read_receipt(&folder, &other_received), record);
        assert_eq!(read_receipt(&f.root.join("project"), &received), record);
        second.close().await;
        f.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ws_distinguishes_a_stale_project_from_placed_history_with_unknown_sync() {
    for changed in [true, false] {
        let f = AgentHttpFixture::with_nested_project().await;
        let home = engine_home(&f);
        let mut ws = Socket::open(&f, &f.cookie).await;
        let record = transcript("codex");
        let (request, directory) =
            receipt(&mut ws, params(&f, "codex", &record), "codex", &record).await;
        let broker = &f.server.shared.work_transfer;
        if changed {
            let (entered, release) = broker.pause_install_for_test(false);
            let id = ws.send_call(INSTALL, Some(request.clone())).await;
            timeout(WAIT, entered).await.unwrap().unwrap();
            switch_project(&f);
            release.send(()).unwrap();
            failed(ws.reply(id).await, "agent_changed");
        } else {
            let prior = ws
                .call("agent_sessions", Some(json!({"kind":"codex"})))
                .await;
            assert_eq!(prior["result"]["sessions"], json!([]));
            broker.fail_install_sync_for_test();
            failed(
                ws.call(INSTALL, Some(request)).await,
                "transfer_sync_unknown",
            );
            let reply = ws
                .call("agent_sessions", Some(json!({"kind":"codex"})))
                .await;
            assert_eq!(reply["result"]["sessions"][0]["session_id"], SESSION);
        }
        assert_eq!(histories(&home), usize::from(!changed));
        assert_eq!(read_receipt(&f.root.join("project"), &directory), record);
        ws.close().await;
        f.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn finished_install_with_a_changed_reply_scope_retains_history_without_disclosing_old_paths()
{
    let f = AgentHttpFixture::with_nested_project().await;
    let home = engine_home(&f);
    let mut ws = Socket::open(&f, &f.cookie).await;
    let record = transcript("claude");
    let (request, directory) =
        receipt(&mut ws, params(&f, "claude", &record), "claude", &record).await;
    let (entered, release) = f
        .server
        .shared
        .work_transfer
        .pause_wire_for_test(WireStage::Acceptance);
    let id = ws.send_call(INSTALL, Some(request)).await;
    timeout(WAIT, entered).await.unwrap().unwrap();
    assert_eq!(histories(&home), 1);
    switch_project(&f);
    release.send(()).unwrap();
    failed(ws.reply(id).await, "transfer_result_unknown");
    assert_eq!(histories(&home), 1);
    assert_eq!(read_receipt(&f.root.join("project"), &directory), record);
    ws.close().await;
    f.finish().await;
}
