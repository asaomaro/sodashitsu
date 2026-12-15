use super::{pane_question_ws::Socket, *};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use std::{fs, os::unix::fs::PermissionsExt};

const METHOD: &str = "agent_fork_preview";
const WORKTREE: &str = "agent_fork_worktree_preview";
const LAUNCH: &str = "agent_fork_start";
const STATUS: &str = "agent_fork_status";
const SESSION: &str = "16be46e5-4d88-4d13-9685-75acd51861ae";
const CLEARED_SESSION: &str = "5efc90f9-31b6-48da-824d-bce5427b468e";

async fn input(screen: &mut Socket, pane: Uuid, run: Uuid, text: &str) {
    let reply = screen
        .call(
            "pane_input",
            Some(json!({"pane_id":pane,"run_id":run,"data_base64":URL_SAFE_NO_PAD.encode(text)})),
        )
        .await;
    assert_eq!(reply["result"]["accepted_bytes"], text.len(), "{reply}");
}

async fn wait_for_file(path: &std::path::Path) {
    tokio::time::timeout(Duration::from_secs(4), async {
        while !path.exists() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
}

async fn preview_worktree(screen: &mut Socket, params: Value) -> Value {
    tokio::time::timeout(Duration::from_secs(4), async {
        loop {
            let reply = screen.call(WORKTREE, Some(params.clone())).await;
            if reply["error"]["code"] != "capacity" {
                return reply;
            }
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
    })
    .await
    .unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn fork_preview_reads_only_the_current_local_run_and_report() {
    use crate::runtime::{
        lifecycle::RunSendGate,
        panes::{ForkChild, ForkReservation, ForkSource},
    };

    let f = AgentHttpFixture::new().await;
    let mut screen = Socket::open(&f, &f.cookie).await;
    let response = f
        .client
        .post(format!("{}/api/v1/workspaces", f.server.url()))
        .header("cookie", &f.cookie)
        .json(&json!({"cwd":f.root,"shell":"/bin/sh"}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    let created: Value = response.json().await.unwrap();
    let workspace = created["workspace_id"]
        .as_str()
        .unwrap()
        .parse::<Uuid>()
        .unwrap();
    let original = f.server.shared.panes.current().unwrap();
    let pane = original
        .snapshot()
        .workspaces
        .iter()
        .find(|entry| entry.id == workspace)
        .unwrap()
        .tabs[0]
        .panes[0]
        .id;
    let (address, mut claim) = child_scope(&f.server, &f.secret(), pane).await;
    let run = claim.target.run_id;
    let params = json!({"workspace_id":workspace,"pane_id":pane,"run_id":run});

    let mut forged = params.clone();
    forged["session_id"] = json!(SESSION);
    let invalid = screen.call(METHOD, Some(forged)).await;
    assert_eq!(invalid["error"]["code"], "invalid_request", "{invalid}");
    let mut forged = params.clone();
    forged["run_id"] = json!(Uuid::new_v4());
    assert!(
        screen
            .call(METHOD, Some(forged))
            .await
            .get("error")
            .is_some()
    );
    let absent = screen.call(METHOD, Some(params.clone())).await;
    assert_eq!(
        absent["result"],
        json!({"status":"unavailable","reason":"no_session_id"})
    );

    claim.operation = start(Engine::Claude, A_SESSION);
    assert_eq!(
        invoke(&address, &claim).await,
        Reply::ReportAccepted(claim.target)
    );
    let invalid_report = screen.call(METHOD, Some(params.clone())).await;
    assert_eq!(
        invalid_report["result"],
        json!({"status":"unavailable","reason":"bad_session_id"})
    );
    claim.operation = start(Engine::Claude, SESSION);
    assert_eq!(
        invoke(&address, &claim).await,
        Reply::ReportAccepted(claim.target)
    );
    let absent_agent = screen.call(METHOD, Some(params.clone())).await;
    assert_eq!(
        absent_agent["result"],
        json!({"status":"unavailable","reason":"no_agent"})
    );

    let fixture_dir = f.root.join("foreground");
    fs::create_dir(&fixture_dir).unwrap();
    let directory = fixture_dir.join("agent-place");
    fs::create_dir(&directory).unwrap();
    let claude = fixture_dir.join("claude");
    fs::copy("/usr/bin/python3", &claude).unwrap();
    let script = fixture_dir.join("fixture.py");
    fs::write(
        &script,
        r#"import os
import pathlib
import socket
import sys
import threading
import time

claim, marker = sys.argv[1:]
marker = pathlib.Path(marker)
marker.with_suffix('.pgid').write_text(str(os.getpgrp()))

def report(claim, marker):
    with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as peer:
        peer.connect('\0' + os.environ['SODA_PANE_SOCKET'])
        peer.sendall(pathlib.Path(claim).read_bytes())
        reply = peer.makefile('rb').readline()
    temporary = marker.with_suffix('.tmp')
    temporary.write_bytes(reply)
    temporary.rename(marker)

def wait_for_signal(name):
    while not marker.with_name(name).exists():
        time.sleep(.01)

def change_conversation_and_directory():
    wait_for_signal('clear-trigger')
    report(marker.with_name('clear-claim'), marker.with_name('clear-reply'))
    wait_for_signal('move-trigger')
    os.chdir(marker.with_name('new-agent-place'))
    marker.with_name('move-complete').touch()

if marker.name == 'replacement':
    os.chdir(marker.parent)
    report(claim, marker)
    while True:
        time.sleep(.01)
elif claim != '-':
    os.chdir(marker.parent / 'agent-place')
    report(claim, marker)
    threading.Thread(target=change_conversation_and_directory, daemon=True).start()
else:
    marker.touch()
for line in sys.stdin:
    if line == 'start-replacement\n':
        marker.with_name('replacement-trigger').touch()
    elif line == 'fork-stop\n':
        break
    else:
        recorded = marker.with_name('origin-input.tmp')
        recorded.write_text(line)
        recorded.rename(marker.with_name('origin-input'))
"#,
    )
    .unwrap();
    let claim_path = fixture_dir.join("claim");
    fs::write(&claim_path, claim.encode()).unwrap();
    let first_marker = fixture_dir.join("first");
    let second_marker = fixture_dir.join("second");
    let coordinator = fixture_dir.join("coordinate.py");
    fs::write(
        &coordinator,
        r#"from pathlib import Path
import subprocess
import sys
import time

actor, script, claim, first, second = sys.argv[1:]
first = Path(first)
with subprocess.Popen([actor, script, claim, first]) as original:
    while original.poll() is None and not first.with_name('replacement-trigger').exists():
        time.sleep(.01)
    if original.poll() is None:
        with subprocess.Popen(
            [actor, script, first.with_name('replacement-claim'), first.with_name('replacement')],
            stdin=subprocess.DEVNULL,
        ) as replacement:
            original.wait()
            replacement.terminate()
subprocess.run([actor, script, '-', second], check=True)
"#,
    )
    .unwrap();
    // A single foreground job runs the reporting processes as siblings.
    let sequence = format!(
        "/usr/bin/python3 {} {} {} {} {} {}\n",
        coordinator.display(),
        claude.display(),
        script.display(),
        claim_path.display(),
        first_marker.display(),
        second_marker.display(),
    );
    input(&mut screen, pane, run, &sequence).await;
    wait_for_file(&first_marker).await;
    assert_eq!(
        Reply::parse(&fs::read(&first_marker).unwrap()).unwrap(),
        Reply::ReportAccepted(claim.target)
    );
    // Keep a normal management watch alive while fork uses the same owner's
    // ordinary observation slot. The watch must already have an actual sample.
    let mut watcher = Socket::open(&f, &f.cookie).await;
    let subscription = Uuid::new_v4();
    let watched = watcher
        .call(
            "agent_display_watch",
            Some(json!({
                "subscription_id":subscription,
                "panes":[{"workspace_id":workspace,"pane_id":pane,"run_id":run}],
            })),
        )
        .await;
    assert_eq!(
        watched["result"]["subscription_id"],
        subscription.to_string()
    );
    if watched["result"]["rows"][0]["status"] != "observed" {
        tokio::time::timeout(Duration::from_secs(4), async {
            loop {
                let event = watcher.value().await;
                if event["event"] == "agent_display_changed"
                    && event["subscription_id"] == subscription.to_string()
                    && event["rows"][0]["status"] == "observed"
                {
                    break;
                }
            }
        })
        .await
        .unwrap();
    }
    let available = tokio::time::timeout(Duration::from_secs(4), async {
        loop {
            tokio::time::sleep(Duration::from_millis(150)).await;
            let result = screen.call(METHOD, Some(params.clone())).await;
            if result["result"]["status"] == "available" {
                break result;
            }
            assert!(
                result["result"]["reason"] == "no_agent" || result["error"]["code"] == "capacity",
                "{result}"
            );
        }
    })
    .await
    .unwrap();
    drop(watcher);
    let preview_id: Uuid =
        serde_json::from_value(available["result"]["preview_id"].clone()).unwrap();
    assert!(!preview_id.is_nil());
    assert_eq!(
        available["result"],
        json!({"status":"available","session_head":"16be46e5","preview_id":preview_id,"engine":"claude"})
    );
    assert!(!available.to_string().contains(SESSION));
    assert!(Arc::ptr_eq(
        &original,
        &f.server.shared.panes.current().unwrap()
    ));

    let mut worktree = params.clone();
    worktree["branch"] = json!("feature/Claude");
    let mut wrong_path = worktree.clone();
    wrong_path["cwd"] = json!(f.root);
    let rejected = screen.call(WORKTREE, Some(wrong_path)).await;
    assert_eq!(rejected["error"]["code"], "invalid_request");
    let outside_git = preview_worktree(&mut screen, worktree.clone()).await;
    assert_eq!(
        outside_git["result"],
        json!({"status":"unavailable","reason":"not_git_repository"}),
        "{outside_git}"
    );
    let git = crate::runtime::git_history::tests::fixture_git;
    git(&directory, &["init", "-q", "-b", "main"]);
    git(&directory, &["commit", "-qm", "seed", "--allow-empty"]);
    fs::write(directory.join("new-file"), "uncommitted").unwrap();
    let initial = preview_worktree(&mut screen, params.clone()).await;
    assert_eq!(initial["result"]["status"], "available", "{initial}");
    assert!(
        initial["result"]
            .get("first_notice_available")
            .unwrap()
            .is_null()
    );
    let inspected = preview_worktree(&mut screen, worktree).await;
    assert_eq!(inspected["result"]["status"], "available", "{inspected}");
    assert_eq!(inspected["result"]["preview_id"], preview_id.to_string());
    assert_eq!(inspected["result"]["session_head"], "16be46e5");
    assert_eq!(
        inspected["result"]["git"]["repo_root"],
        directory.to_str().unwrap()
    );
    assert_eq!(inspected["result"]["git"]["repo_name"], "agent-place");
    assert_eq!(inspected["result"]["git"]["dirty_count"], 1);
    assert_eq!(inspected["result"]["git"]["branch_exists"], false);
    assert_eq!(inspected["result"]["git"]["target_occupied"], false);
    assert_eq!(inspected["result"]["first_notice_available"], true);
    assert!(!f.server.shared.files.directory().join("worktrees").exists());
    assert!(Arc::ptr_eq(
        &original,
        &f.server.shared.panes.current().unwrap()
    ));

    let shared = &f.server.shared;
    let mut worktree_observer = Socket::open(&f, &f.cookie).await;
    let (git_running, git_resume) = shared
        .git_history
        .pause_next_project_git_child(std::path::PathBuf::from("/usr/bin/git"));
    tokio::time::sleep(Duration::from_millis(350)).await;
    let waiting = worktree_observer
        .send_call(WORKTREE, Some(params.clone()))
        .await;
    tokio::time::timeout(Duration::from_secs(2), git_running)
        .await
        .unwrap()
        .unwrap();
    input(&mut screen, pane, run, "WORKTREE_WHILE_GIT_IS_RUNNING\n").await;
    let marker = fixture_dir.join("origin-input");
    wait_for_file(&marker).await;
    assert_eq!(
        fs::read_to_string(&marker).unwrap(),
        "WORKTREE_WHILE_GIT_IS_RUNNING\n"
    );
    fs::remove_file(marker).unwrap();
    assert!(Arc::ptr_eq(&original, &shared.panes.current().unwrap()));
    git_resume.send(()).unwrap();
    let after_git = worktree_observer.reply(waiting).await;
    assert_eq!(after_git["result"]["status"], "available", "{after_git}");

    let new_login = f
        .client
        .post(format!("{}/api/v1/login", f.server.url()))
        .json(&json!({"token":f.token.expose()}))
        .send()
        .await
        .unwrap();
    assert_eq!(new_login.status(), StatusCode::OK);
    let short_lived = new_login.headers()["set-cookie"]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap();
    let mut expired_worktree = Socket::open(&f, short_lived).await;
    let publication = shared.agent_usage.publication_fixture();
    tokio::time::sleep(Duration::from_millis(350)).await;
    let pending = expired_worktree
        .send_call(WORKTREE, Some(params.clone()))
        .await;
    tokio::time::timeout(Duration::from_secs(2), publication.ready.notified())
        .await
        .unwrap();
    let logout = f
        .client
        .post(format!("{}/api/v1/logout", f.server.url()))
        .header("cookie", short_lived)
        .send()
        .await
        .unwrap();
    assert_eq!(logout.status(), StatusCode::OK);
    publication.resume.notify_one();
    expired_worktree.closed_without_reply(pending).await;

    let caller = shared.agents.caller(f.secret()).unwrap();
    let request = sodashitsu_agent_observation::Request::new(workspace, pane, run).unwrap();
    let target = shared.agents.bind(caller, request).unwrap();
    let scope = shared.panes.binding_scope(target).await.unwrap();
    let origin = scope.reported_origin().unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(6);
    let place = tokio::task::spawn_blocking(move || origin.directory(deadline))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(place.path(), directory);
    let connection = shared
        .clients
        .connection(&shared.auth, f.secret(), screen.id.parse().unwrap())
        .unwrap();
    let cancellation = Arc::new(RunSendGate::default());
    let place = Arc::new(place);
    let source = ForkSource::new(
        scope,
        Engine::Claude,
        connection.clone(),
        None,
        cancellation,
        place,
        deadline,
        ForkReservation::acquire(pane).unwrap(),
    )
    .unwrap();
    assert!(!source.operation_id().is_nil());
    assert!(matches!(
        ForkReservation::acquire(pane),
        Err(crate::runtime::Error::Busy)
    ));
    let child: ForkChild = shared
        .panes
        .create_fork_child(source.clone())
        .await
        .unwrap();
    assert_eq!(child.workspace_id, workspace);
    assert_ne!(child.pane_id, pane);
    assert_ne!(child.run_id, run);
    child.wait_for_shell(&source).await.unwrap();
    crate::runtime::ws::ForkReadiness::check_limits_for_test(&child);
    source.scope.check_run().unwrap();
    let graph = screen.call("graph_links_get", None).await;
    assert_eq!(graph["result"]["links"], json!([]));
    let temporary = shared
        .panes
        .create_fork_child(source.clone())
        .await
        .unwrap();
    let (reached, resume) = shared
        .panes
        .graph_owner_for_test(temporary.pane_id)
        .await
        .unwrap()
        .pause_next_fork_retirement();
    let hub = shared.panes.clone();
    let discarding = tokio::spawn(async move { hub.discard_empty_fork_child(&temporary).await });
    tokio::time::timeout(Duration::from_secs(2), reached)
        .await
        .unwrap()
        .unwrap();
    let recorded_input = fixture_dir.join("origin-input");
    input(&mut screen, pane, run, "input-while-reaping\n").await;
    wait_for_file(&recorded_input).await;
    assert_eq!(
        fs::read_to_string(&recorded_input).unwrap(),
        "input-while-reaping\n"
    );
    fs::remove_file(recorded_input).unwrap();
    resume.send(()).unwrap();
    assert!(discarding.await.unwrap().unwrap());
    drop(source);
    input(&mut screen, child.pane_id, child.run_id, ":\n").await;
    assert!(!shared.panes.discard_empty_fork_child(&child).await.unwrap());

    let bin = f.root.join("launch'bin");
    fs::create_dir(&bin).unwrap();
    let launched_marker = f.root.join("launched-argv");
    let writing_marker = f.root.join("launched-argv.tmp");
    let executable = bin.join("claude");
    fs::write(
        &executable,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$PWD\" \"$@\" > '{}'\n/bin/mv '{}' '{}'\n",
            writing_marker.display(),
            writing_marker.display(),
            launched_marker.display(),
        ),
    )
    .unwrap();
    fs::set_permissions(&executable, fs::Permissions::from_mode(0o700)).unwrap();
    shared
        .operator_requests
        .set_launch_path_for_test(bin.into_os_string());

    claim.operation = Invocation::AgentReport(Event::Start {
        engine: Engine::Claude,
        session: SessionId::parse(CLEARED_SESSION).unwrap(),
        source: Source::Clear,
    });
    fs::write(fixture_dir.join("clear-claim"), claim.encode()).unwrap();
    let (entered, release) = shared.files.pause_next_domain_publication();
    let fork_call = screen.send_call(LAUNCH, Some(params.clone())).await;
    tokio::time::timeout(Duration::from_secs(2), entered)
        .await
        .unwrap()
        .unwrap();
    let mut peer = Socket::open(&f, &f.cookie).await;
    let duplicate = peer.call(LAUNCH, Some(params.clone())).await;
    assert_eq!(duplicate["error"]["code"], "capacity", "{duplicate}");
    input(&mut peer, pane, run, "input-while-saving\n").await;
    let origin_input = fixture_dir.join("origin-input");
    wait_for_file(&origin_input).await;
    assert_eq!(
        fs::read_to_string(origin_input).unwrap(),
        "input-while-saving\n"
    );
    // The initial lookup already used SESSION. The same process sends a
    // SessionStart with source=clear while its fork child is being prepared.
    fs::write(fixture_dir.join("clear-trigger"), "").unwrap();
    drop(release);
    let clear_reply = fixture_dir.join("clear-reply");
    wait_for_file(&clear_reply).await;
    assert_eq!(
        Reply::parse(&fs::read(clear_reply).unwrap()).unwrap(),
        Reply::ReportAccepted(claim.target)
    );
    let started = screen.reply(fork_call).await;
    assert_eq!(started["result"]["status"], "launched", "{started}");
    assert_eq!(started["result"]["child"]["workspace_id"], json!(workspace));
    let issued_pane: Uuid =
        serde_json::from_value(started["result"]["child"]["pane_id"].clone()).unwrap();
    let issued_run: Uuid =
        serde_json::from_value(started["result"]["child"]["run_id"].clone()).unwrap();
    let started_operation: Uuid =
        serde_json::from_value(started["result"]["operation_id"].clone()).unwrap();
    assert!(shared.fork_readiness.contains_child(
        started_operation,
        sodashitsu_agent_observation::Request::new(workspace, issued_pane, issued_run).unwrap()
    ));
    let mut progress_query = started["result"]["child"].clone();
    progress_query["operation_id"] = json!(started_operation);
    let progress = peer.call(STATUS, Some(progress_query.clone())).await;
    assert_eq!(progress["result"]["operation_id"], json!(started_operation));
    assert_eq!(progress["result"]["child"], started["result"]["child"]);
    assert_eq!(progress["result"]["status"], "detecting", "{progress}");
    let mut other_run = progress_query.clone();
    other_run["run_id"] = json!(Uuid::new_v4());
    let unassociated = peer.call(STATUS, Some(other_run)).await;
    assert_eq!(unassociated["error"]["code"], "agent_not_found");
    let mut extra = progress_query.clone();
    extra["session_id"] = json!(SESSION);
    let malformed = peer.call(STATUS, Some(extra)).await;
    assert_eq!(malformed["error"]["code"], "invalid_request");
    let auth_url = f.server.url();
    let another_login = f
        .client
        .post(format!("{auth_url}/api/v1/login"))
        .json(&json!({"token":f.token.expose()}))
        .send()
        .await
        .unwrap();
    assert_eq!(another_login.status(), StatusCode::OK);
    let another_cookie = another_login.headers()["set-cookie"]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap();
    let mut revoked = Socket::open(&f, another_cookie).await;
    let publication = shared.agent_usage.publication_fixture();
    let in_flight = revoked
        .send_call(STATUS, Some(progress_query.clone()))
        .await;
    tokio::time::timeout(Duration::from_secs(2), publication.ready.notified())
        .await
        .unwrap();
    let logout = f
        .client
        .post(format!("{auth_url}/api/v1/logout"))
        .header("cookie", another_cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(logout.status(), StatusCode::OK);
    publication.resume.notify_one();
    revoked.closed_without_reply(in_flight).await;
    assert_ne!(issued_pane, pane);
    assert_ne!(issued_run, run);
    wait_for_file(&launched_marker).await;
    let argv = fs::read_to_string(&launched_marker).unwrap();
    assert_eq!(
        argv.lines().collect::<Vec<_>>(),
        [
            directory.to_str().unwrap(),
            "--resume",
            CLEARED_SESSION,
            "--fork-session"
        ]
    );
    let shell_returned = f.root.join("child-shell-returned");
    input(
        &mut screen,
        issued_pane,
        issued_run,
        &format!(": > '{}'\n", shell_returned.display()),
    )
    .await;
    wait_for_file(&shell_returned).await;

    let publication = shared.agent_usage.publication_fixture();
    let in_flight = screen.send_call(STATUS, Some(progress_query.clone())).await;
    tokio::time::timeout(Duration::from_secs(2), publication.ready.notified())
        .await
        .unwrap();
    let stopped_child = f
        .client
        .post(format!(
            "{}/api/v1/panes/{issued_pane}/stop",
            f.server.url()
        ))
        .header("cookie", &f.cookie)
        .header("soda-connection-id", &peer.id)
        .header("soda-run-id", issued_run.to_string())
        .send()
        .await
        .unwrap();
    assert_eq!(stopped_child.status(), StatusCode::OK);
    publication.resume.notify_one();
    let stale = screen.reply(in_flight).await;
    assert_eq!(stale["error"]["code"], "agent_changed", "{stale}");
    let retired = peer.call(STATUS, Some(progress_query)).await;
    assert_eq!(retired["result"]["status"], "failed");
    assert_eq!(retired["result"]["reason"], "child_changed");

    let known_origins = peer.call("graph_fork_origins_get", None).await["result"].clone();
    assert!(known_origins["origins"].is_array());
    fs::remove_file(&launched_marker).unwrap();
    shared
        .panes
        .graph_owner_for_test(pane)
        .await
        .unwrap()
        .omit_next_fork_receipt();
    let uncertain = screen.call(LAUNCH, Some(params.clone())).await;
    assert_eq!(
        uncertain["result"]["status"], "outcome_unknown",
        "{uncertain}"
    );
    let uncertain_pane: Uuid =
        serde_json::from_value(uncertain["result"]["child"]["pane_id"].clone()).unwrap();
    let uncertain_run: Uuid =
        serde_json::from_value(uncertain["result"]["child"]["run_id"].clone()).unwrap();
    let uncertain_operation: Uuid =
        serde_json::from_value(uncertain["result"]["operation_id"].clone()).unwrap();
    assert!(
        !shared.fork_readiness.contains_child(
            uncertain_operation,
            sodashitsu_agent_observation::Request::new(workspace, uncertain_pane, uncertain_run)
                .unwrap()
        )
    );
    // A possibly written command must never leave an awaiting name reservation.
    assert!(!shared.agents.names.start_exists(uncertain_operation));
    let mut unknown_query = uncertain["result"]["child"].clone();
    unknown_query["operation_id"] = json!(uncertain_operation);
    let unverified = peer.call(STATUS, Some(unknown_query)).await;
    assert_eq!(unverified["error"]["code"], "agent_not_found");
    wait_for_file(&launched_marker).await;
    assert!(
        fs::read_to_string(&launched_marker)
            .unwrap()
            .contains(CLEARED_SESSION)
    );
    input(&mut screen, uncertain_pane, uncertain_run, ":\n").await;
    assert_eq!(
        peer.call("graph_fork_origins_get", None).await["result"],
        known_origins
    );

    let before = shared.panes.current().unwrap();
    let mut stale_preview = params.clone();
    stale_preview["preview_id"] = json!(preview_id);
    let rejected = screen.call(LAUNCH, Some(stale_preview)).await;
    assert_eq!(rejected["error"]["code"], "agent_changed", "{rejected}");
    assert!(Arc::ptr_eq(&before, &shared.panes.current().unwrap()));

    let next_directory = fixture_dir.join("new-agent-place");
    fs::create_dir(&next_directory).unwrap();
    fs::remove_file(&launched_marker).unwrap();
    let (entered, release) = shared.files.pause_next_domain_publication();
    let fork_call = screen.send_call(LAUNCH, Some(params.clone())).await;
    tokio::time::timeout(Duration::from_secs(2), entered)
        .await
        .unwrap()
        .unwrap();
    fs::write(fixture_dir.join("move-trigger"), "").unwrap();
    wait_for_file(&fixture_dir.join("move-complete")).await;
    drop(release);
    let cancelled = screen.reply(fork_call).await;
    assert_eq!(cancelled["result"]["status"], "cancelled", "{cancelled}");
    assert!(cancelled["result"]["child"].is_null(), "{cancelled}");
    assert!(!launched_marker.exists());

    fs::remove_dir(&next_directory).unwrap();
    let unavailable = tokio::time::timeout(Duration::from_secs(4), async {
        loop {
            tokio::time::sleep(Duration::from_millis(150)).await;
            let result = screen.call(METHOD, Some(params.clone())).await;
            if result["error"]["code"] != "capacity" {
                break result;
            }
        }
    })
    .await
    .unwrap();
    assert_eq!(
        unavailable["result"],
        json!({"status":"unavailable","reason":"working_directory_unavailable"})
    );
    let caller = shared.agents.caller(f.secret()).unwrap();
    let target = shared.agents.bind(caller, request).unwrap();
    let prior = shared.panes.binding_scope(target).await.unwrap();
    assert!(prior.matches_reported_foreground());
    let reader = shared
        .agents
        .fork_input_reader(&f.secret(), request, None)
        .unwrap();
    let target = shared.agents.bind_fork_read(&reader).unwrap();
    let fork_report = shared.panes.fork_binding_scope(target).await.unwrap();
    assert_eq!(fork_report.report_revision(), prior.report_revision());
    assert!(
        fork_report
            .publish_report(&connection, None, || Ok(()))
            .is_ok()
    );
    fs::write(fixture_dir.join("replacement-claim"), claim.encode()).unwrap();
    input(&mut peer, pane, run, "start-replacement\n").await;
    let replacement = fixture_dir.join("replacement");
    wait_for_file(&replacement).await;
    assert_eq!(
        Reply::parse(&fs::read(&replacement).unwrap()).unwrap(),
        Reply::ReportAccepted(claim.target)
    );
    assert_eq!(
        fs::read(first_marker.with_extension("pgid")).unwrap(),
        fs::read(replacement.with_extension("pgid")).unwrap()
    );
    assert!(prior.matches_reported_foreground());
    let mut written = false;
    assert!(
        fork_report
            .publish_report(&connection, None, || {
                written = true;
                Ok(())
            })
            .is_err()
    );
    assert!(!written, "retired child report must not authorize a write");
    assert!(matches!(
        prior.publish_report_to_run(&connection, None, child.run_id, &child.run, || Ok(())),
        Err(crate::runtime::agents::Failure::Changed)
    ));
    input(&mut screen, pane, run, "fork-stop\n").await;
    wait_for_file(&second_marker).await;
    assert_eq!(
        fs::read(first_marker.with_extension("pgid")).unwrap(),
        fs::read(second_marker.with_extension("pgid")).unwrap()
    );
    let result = tokio::time::timeout(Duration::from_secs(4), async {
        loop {
            tokio::time::sleep(Duration::from_millis(150)).await;
            let result = screen.call(METHOD, Some(params.clone())).await;
            if result["error"]["code"] != "capacity" {
                break result;
            }
        }
    })
    .await
    .unwrap();
    assert_eq!(
        result["result"],
        json!({"status":"unavailable","reason":"reported_agent_changed"})
    );
    claim.operation = end(Engine::Claude, CLEARED_SESSION);
    assert_eq!(
        invoke(&address, &claim).await,
        Reply::ReportAccepted(claim.target)
    );
    let ended = screen.call(LAUNCH, Some(params.clone())).await;
    assert_eq!(
        ended["result"],
        json!({"status":"unavailable","reason":"no_session_id"})
    );
    let status_url = format!("{}/api/v1/panes/{pane}", f.server.url());
    let stopped = f
        .client
        .post(format!("{status_url}/stop"))
        .header("cookie", &f.cookie)
        .header("soda-connection-id", &screen.id)
        .header("soda-run-id", run.to_string())
        .send()
        .await
        .unwrap();
    assert_eq!(stopped.status(), StatusCode::OK);
    let restarted = f
        .client
        .post(format!("{status_url}/start"))
        .header("cookie", &f.cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(restarted.status(), StatusCode::OK);
    let status: Value = f
        .client
        .get(format!("{status_url}/status"))
        .header("cookie", &f.cookie)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_ne!(status["run_id"], json!(run));
    let replaced = screen.call(LAUNCH, Some(params)).await;
    assert!(replaced.get("error").is_some(), "{replaced}");
    assert!(!launched_marker.exists());
    peer.close().await;
    screen.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn checked_prompt_writes_once_and_rejects_same_run_report_clear_before_write() {
    use sodashitsu_agent_observation::{Evidence, Reply as Observation};
    use sodashitsu_protocol::agent_keys::{Outcome, Target};

    let f = AgentHttpFixture::new().await;
    let dir = f.root.join("checked-prompt");
    let (launcher, captured, _) = crate::runtime::test_graph_pty::recording_key_agent(&dir);
    // Extend the actual PTY actor so that the reporting process and input target
    // are the same Python process, including across SessionStart(clear).
    let script_path = dir.join("keys.py");
    let script = fs::read_to_string(&script_path).unwrap();
    let script = script.replace("import select\n", "import select\nimport socket\n");
    let script = script.replace(
        "    while True:\n",
        r#"    while True:
        claim = Path(sys.argv[1]).with_name('next-claim')
        if claim.exists():
            with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as peer:
                peer.connect('\0' + os.environ['SODA_PANE_SOCKET'])
                peer.sendall(claim.read_bytes())
                response = peer.makefile('rb').readline()
            claim.unlink()
            Path(sys.argv[1]).with_name('report-reply').write_bytes(response)
"#,
    );
    fs::write(&script_path, script).unwrap();
    let mut socket = Socket::open(&f, &f.cookie).await;
    let created = f
        .client
        .post(format!("{}/api/v1/workspaces", f.server.url()))
        .header("cookie", &f.cookie)
        .json(&json!({"cwd":f.root,"shell":"/bin/bash"}))
        .send()
        .await
        .unwrap();
    assert_eq!(created.status(), StatusCode::CREATED);
    let created: Value = created.json().await.unwrap();
    let workspace: Uuid = serde_json::from_value(created["workspace_id"].clone()).unwrap();
    let shared = &f.server.shared;
    let source = shared.panes.source();
    let old = source.current().unwrap();
    let mut document = old.snapshot().clone();
    let w = document
        .workspaces
        .iter_mut()
        .find(|w| w.id == workspace)
        .unwrap();
    let tab = w.tabs[0].id;
    let pane = w.tabs[0].panes[0].id;
    w.project_dir = Some(f.root.to_str().unwrap().to_owned());
    source
        .publish_fixture(
            &old,
            Arc::new(sodashitsu_domain::SessionDocument::new(document).unwrap()),
            &shared.clients,
        )
        .unwrap();
    let (_, mut claim) = child_scope(&f.server, &f.secret(), pane).await;
    let run = claim.target.run_id;
    // An interactive shell owns the PTY session; the Codex actor is a distinct
    // foreground job, matching real hook provenance and the GUI setup.
    let command = launcher.to_str().unwrap();
    assert!(
        command
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/_.-".contains(&b))
    );
    input(&mut socket, pane, run, &format!("{command}\n")).await;
    wait_for_file(&captured).await;
    claim.operation = start(Engine::Codex, SESSION);
    fs::write(dir.join("next-claim"), claim.encode()).unwrap();
    let report_reply = dir.join("report-reply");
    wait_for_file(&report_reply).await;
    assert_eq!(
        Reply::parse(&fs::read(&report_reply).unwrap()).unwrap(),
        Reply::ReportAccepted(claim.target)
    );
    fs::remove_file(&report_reply).unwrap();

    let target = tokio::time::timeout(Duration::from_secs(6), async {
        loop {
            let response = f
                .client
                .post(format!("{}/api/v1/agents/observe", f.server.url()))
                .header("cookie", &f.cookie)
                .json(&json!({"workspace_id":workspace,"pane_id":pane,"run_id":run}))
                .send()
                .await
                .unwrap();
            if response.status() == StatusCode::OK
                && let Ok(result) = Observation::parse(&response.bytes().await.unwrap())
                && let Some(actor) = result
                    .agent()
                    .filter(|actor| actor.evidence() == Evidence::ScreenIdle)
            {
                break Target::new(workspace, pane, run, actor.id()).unwrap();
            }
            tokio::time::sleep(Duration::from_millis(150)).await;
        }
    })
    .await
    .unwrap();
    let mut target_json =
        json!({"workspace_id":workspace,"pane_id":pane,"run_id":run,"agent_id":target.agent_id});
    target_json["name"] = json!("worker");
    let name = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let reply = socket
                .call("agent_name_set", Some(target_json.clone()))
                .await;
            if reply["error"]["code"] != "capacity" {
                break reply;
            }
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(name["result"]["name"], "worker", "{name}");
    let subscription = Uuid::new_v4();
    let watched = socket.call("agent_session_tools_watch", Some(json!({"workspace_id":workspace,"pane_id":pane,"run_id":run,"subscription_id":subscription}))).await;
    let source_ref = watched["result"]["source"].clone();
    assert_eq!(source_ref["session_id"], SESSION);
    let params = |text| json!({"workspace_id":workspace,"pane_id":pane,"run_id":run,"agent_id":target.agent_id,"text":text,"source":source_ref,"tab_id":tab,"project_dir":f.root,"name":"worker"});
    let first = socket
        .call("agent_prompt_checked", Some(params("hello")))
        .await;
    let receipt =
        sodashitsu_protocol::agent_prompt::Reply::parse(&first["result"], target, "hello")
            .unwrap_or_else(|| panic!("checked prompt first response: {first}"));
    assert_eq!(receipt.write, Outcome::Written { bytes: 18 });
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            if fs::read(&captured)
                .unwrap_or_default()
                .ends_with(b"\x1b[200~hello\x1b[201~\r")
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    let prior = fs::read(&captured).unwrap();
    let probe = shared.panes.graph_owner_for_test(pane).await.unwrap();
    let (entered, release) = probe.pause_next_graph_receipt(false);
    let pending = socket
        .send_call("agent_prompt_checked", Some(params("forbidden")))
        .await;
    tokio::time::timeout(Duration::from_secs(3), entered)
        .await
        .unwrap()
        .unwrap();
    claim.operation = Invocation::AgentReport(Event::Start {
        engine: Engine::Codex,
        session: SessionId::parse(CLEARED_SESSION).unwrap(),
        source: Source::Clear,
    });
    fs::write(dir.join("next-claim"), claim.encode()).unwrap();
    wait_for_file(&report_reply).await;
    assert_eq!(
        Reply::parse(&fs::read(&report_reply).unwrap()).unwrap(),
        Reply::ReportAccepted(claim.target)
    );
    release.send(()).unwrap();
    let rejected = socket.reply(pending).await;
    let receipt =
        sodashitsu_protocol::agent_prompt::Reply::parse(&rejected["result"], target, "forbidden")
            .expect("tracked unwritten receipt");
    assert_eq!(receipt.write, Outcome::Unwritten);
    assert_eq!(fs::read(&captured).unwrap(), prior);
    socket.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn muse_fork_is_single_and_never_retries_after_parent_report_changes() {
    use sodashitsu_agent_usage::Sources;
    use sodashitsu_protocol::agent_report::{MuseSessionId, Source};
    const PARENT: &str = "01991c52-9c00-7000-8000-000000000001";
    const NEXT_PARENT: &str = "01991c52-9c00-7000-8000-000000000003";
    const NEW_ID: &str = "01991c52-9c00-7000-8000-000000000002";
    // The caller runs this test with a short private TMPDIR for pane.sock.
    let f = AgentHttpFixture::new().await;
    let mut screen = Socket::open(&f, &f.cookie).await;
    let created = f
        .client
        .post(format!("{}/api/v1/workspaces", f.server.url()))
        .header("cookie", &f.cookie)
        .json(&json!({"cwd": f.root, "shell": "/bin/bash"}))
        .send()
        .await
        .unwrap();
    assert_eq!(created.status(), StatusCode::CREATED);
    let created: Value = created.json().await.unwrap();
    let workspace: Uuid = created["workspace_id"].as_str().unwrap().parse().unwrap();
    let pane: Uuid = created["pane_id"].as_str().unwrap().parse().unwrap();
    let bin = f.root.join("bin");
    fs::create_dir(&bin).unwrap();
    let muse = bin.join("muse");
    fs::copy("/usr/bin/python3", &muse).unwrap();
    fs::set_permissions(&muse, fs::Permissions::from_mode(0o700)).unwrap();
    f.server
        .shared
        .operator_requests
        .set_launch_path_for_test(bin.into_os_string());
    f.server
        .shared
        .agent_usage
        .fixture_sources(Sources::new(Some(f.root.clone()), None, None));
    let (address, mut claim) = child_scope(&f.server, &f.secret(), pane).await;
    claim.operation = Invocation::AgentReport(Event::MuseStart {
        session: MuseSessionId::parse(PARENT).unwrap(),
        source: Source::Startup,
    });
    let run = claim.target.run_id;
    let (_, mut next) = child_scope(&f.server, &f.secret(), pane).await;
    next.operation = Invocation::AgentReport(Event::MuseStart {
        session: MuseSessionId::parse(NEXT_PARENT).unwrap(),
        source: Source::Startup,
    });
    let claim_file = f.root.join("claim");
    let next_file = f.root.join("next-claim");
    fs::write(&claim_file, claim.encode()).unwrap();
    fs::write(&next_file, next.encode()).unwrap();
    let ready = f.root.join("ready");
    let changed = f.root.join("changed");
    let change = f.root.join("change-parent");
    let actor = f.root.join("actor.py");
    fs::write(&actor,r##"import os,pathlib,socket,sys,time
claim,next_claim,ready,change,changed=sys.argv[1:]
def send(path):
 with socket.socket(socket.AF_UNIX,socket.SOCK_STREAM) as peer:
  peer.connect('\0'+os.environ['SODA_PANE_SOCKET']);peer.sendall(pathlib.Path(path).read_bytes());return peer.makefile('rb').readline()
pathlib.Path(ready).write_bytes(send(claim))
while not pathlib.Path(change).exists():time.sleep(.01)
pathlib.Path(changed).write_bytes(send(next_claim))
while True:time.sleep(.1)
"##).unwrap();
    fs::write(f.root.join("serve"),r##"import json,pathlib,sys,time
root=pathlib.Path.cwd()
assert json.loads(sys.stdin.readline())['id']==1
if (root/'hold-first').exists():
 (root/'first-initialize-ready').write_text('ready')
 while not (root/'first-initialize-release').exists():time.sleep(.01)
if (root/'hold-second').exists():
 (root/'second-ready').write_text('ready')
 while not (root/'second-release').exists():time.sleep(.01)
print(json.dumps({'jsonrpc':'2.0','id':1,'result':{}}),flush=True)
assert json.loads(sys.stdin.readline())['method']=='initialized'
row=json.loads(sys.stdin.readline())
assert row['method']=='session/fork' and row['id']==2
with (root/'fork-count').open('a') as out:out.write('fork\n')
p=row['params']
print(json.dumps({'jsonrpc':'2.0','id':2,'result':{'session':{'sessionId':'01991c52-9c00-7000-8000-000000000002','forkedFrom':{'sessionId':p['sessionId'],'commandId':p['commandId']}}}}),flush=True)
"##).unwrap();
    fs::write(f.root.join("resume"),r##"import json,os,pathlib,sys,time
with pathlib.Path('resume-calls').open('a') as out:out.write(json.dumps({'args':sys.argv[1:],'cwd':os.getcwd()})+'\n')
while True:time.sleep(.1)
"##).unwrap();
    let command = format!(
        "'{}' '{}' '{}' '{}' '{}' '{}' '{}'\n",
        muse.display(),
        actor.display(),
        claim_file.display(),
        next_file.display(),
        ready.display(),
        change.display(),
        changed.display()
    );
    input(&mut screen, pane, run, &command).await;
    wait_for_file(&ready).await;
    assert_eq!(
        Reply::parse(&fs::read(&ready).unwrap()).unwrap(),
        Reply::ReportAccepted(claim.target)
    );
    let target = json!({"workspace_id":workspace,"pane_id":pane,"run_id":run});
    let mut last_preview = Value::Null;
    let preview = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            last_preview = screen.call(METHOD, Some(target.clone())).await;
            if last_preview["result"]["status"] == "available" {
                break last_preview.clone();
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .unwrap_or_else(|_| {
        panic!("Muse fork preview did not become available; last reply: {last_preview}")
    });
    assert_eq!(preview["result"]["engine"], "muse");
    let mut start = target.clone();
    start["preview_id"] = preview["result"]["preview_id"].clone();
    // Saturate the existing two physical IO workers. Fork has not dispatched
    // when start_io rejects this request, so no MSP command may be sent.
    let mut held1 = Socket::open(&f, &f.cookie).await;
    let mut held2 = Socket::open(&f, &f.cookie).await;
    let gate1 = f.server.shared.agent_usage.read_fixture();
    held1.send_call("agent_usage", Some(target.clone())).await;
    tokio::time::timeout(Duration::from_secs(3), gate1.ready.notified())
        .await
        .unwrap();
    let gate2 = f.server.shared.agent_usage.read_fixture();
    held2.send_call("agent_usage", Some(target.clone())).await;
    tokio::time::timeout(Duration::from_secs(3), gate2.ready.notified())
        .await
        .unwrap();
    let not_started = screen.call(LAUNCH, Some(start.clone())).await;
    assert_eq!(
        not_started["result"]["status"], "cancelled",
        "{not_started}"
    );
    assert!(!f.root.join("fork-count").exists());
    assert!(!f.root.join("resume-calls").exists());
    held1.close().await;
    held2.close().await;
    tokio::time::timeout(Duration::from_secs(3), gate1.exited.notified())
        .await
        .unwrap();
    tokio::time::timeout(Duration::from_secs(3), gate2.exited.notified())
        .await
        .unwrap();
    f.server.shared.agent_usage.wait_for_read_capacity().await;
    let before: std::collections::BTreeSet<Uuid> = f
        .server
        .shared
        .panes
        .current()
        .unwrap()
        .snapshot()
        .workspaces
        .iter()
        .flat_map(|w| &w.tabs)
        .flat_map(|t| &t.panes)
        .map(|p| p.id)
        .collect();
    fs::write(f.root.join("hold-first"), "").unwrap();
    let pending_first = screen.send_call(LAUNCH, Some(start.clone())).await;
    wait_for_file(&f.root.join("first-initialize-ready")).await;
    let after: Vec<Uuid> = f
        .server
        .shared
        .panes
        .current()
        .unwrap()
        .snapshot()
        .workspaces
        .iter()
        .flat_map(|w| &w.tabs)
        .flat_map(|t| &t.panes)
        .map(|p| p.id)
        .filter(|id| !before.contains(id))
        .collect();
    assert_eq!(after.len(), 1, "expected the staged child pane");
    let child = after[0];
    let shared = f.server.shared.clone();
    let probe = shared.panes.graph_owner_for_test(child).await.unwrap();
    let before_resize = probe.output_sequence().unwrap();
    let lease = shared.clients.register(&shared.auth, f.secret()).unwrap();
    let geometry = sodashitsu_pty::Geometry {
        cols: 101,
        rows: 39,
        pixel_width: 0,
        pixel_height: 0,
    };
    shared
        .panes
        .call(
            f.secret(),
            Operation::Resize(
                child,
                probe.run,
                lease.grant(&shared.auth).unwrap(),
                geometry,
            ),
        )
        .await
        .unwrap();
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            if probe
                .output_sequence()
                .is_some_and(|now| now > before_resize)
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("child output must change during MSP initialization");
    drop(probe);
    fs::write(f.root.join("first-initialize-release"), "").unwrap();
    let launched = screen.reply(pending_first).await;
    assert_eq!(launched["result"]["status"], "launched", "{launched}");
    drop(lease);
    drop(shared);
    wait_for_file(&f.root.join("resume-calls")).await;
    let lines = fs::read_to_string(f.root.join("resume-calls")).unwrap();
    let rows: Vec<Value> = lines
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["args"], json!([NEW_ID]));
    assert_eq!(rows[0]["cwd"], json!(f.root.to_str().unwrap()));
    assert_eq!(
        fs::read_to_string(f.root.join("fork-count")).unwrap(),
        "fork\n"
    );
    fs::write(f.root.join("hold-second"), "").unwrap();
    let pending = screen.send_call(LAUNCH, Some(start)).await;
    wait_for_file(&f.root.join("second-ready")).await;
    fs::write(&change, "").unwrap();
    wait_for_file(&changed).await;
    assert_eq!(
        Reply::parse(&fs::read(&changed).unwrap()).unwrap(),
        Reply::ReportAccepted(next.target)
    );
    fs::write(f.root.join("second-release"), "").unwrap();
    let result = screen.reply(pending).await;
    assert_ne!(result["result"]["status"], "launched", "{result}");
    assert_eq!(
        fs::read_to_string(f.root.join("fork-count")).unwrap(),
        "fork\n"
    );
    assert_eq!(
        fs::read_to_string(f.root.join("resume-calls"))
            .unwrap()
            .lines()
            .count(),
        1
    );
    screen.close().await;
    drop(address);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn copilot_fork_owns_origin_and_never_resumes_after_bad_target_or_parent_change() {
    use sodashitsu_agent_usage::Sources;
    use sodashitsu_protocol::agent_report::CopilotSessionId;
    const PARENT: &str = "11111111-1111-4111-8111-111111111111";
    const OTHER: &str = "33333333-3333-4333-8333-333333333333";
    const NEW: &str = "22222222-2222-4222-8222-222222222222";
    // Run with a short private TMPDIR, as in the existing fork WS tests.
    let f = AgentHttpFixture::new().await;
    let mut screen = Socket::open(&f, &f.cookie).await;
    let created = f
        .client
        .post(format!("{}/api/v1/workspaces", f.server.url()))
        .header("cookie", &f.cookie)
        .json(&json!({"cwd":f.root,"shell":"/bin/bash"}))
        .send()
        .await
        .unwrap();
    assert_eq!(created.status(), StatusCode::CREATED);
    let created: Value = created.json().await.unwrap();
    let workspace: Uuid = created["workspace_id"].as_str().unwrap().parse().unwrap();
    let pane: Uuid = created["pane_id"].as_str().unwrap().parse().unwrap();
    let (address, mut claim) = child_scope(&f.server, &f.secret(), pane).await;
    let run = claim.target.run_id;
    claim.operation = Invocation::AgentReport(Event::CopilotStart {
        session: CopilotSessionId::parse(PARENT).unwrap(),
    });
    let (_, mut other_claim) = child_scope(&f.server, &f.secret(), pane).await;
    other_claim.operation = Invocation::AgentReport(Event::CopilotStart {
        session: CopilotSessionId::parse(OTHER).unwrap(),
    });
    let claim_file = f.root.join("copilot-claim");
    let other_file = f.root.join("copilot-other");
    fs::write(&claim_file, claim.encode()).unwrap();
    fs::write(&other_file, other_claim.encode()).unwrap();
    let actor_dir = f.root.join("actor-bin");
    let bin = f.root.join("bin");
    fs::create_dir(&actor_dir).unwrap();
    fs::create_dir(&bin).unwrap();
    let actor = actor_dir.join("copilot");
    fs::copy("/usr/bin/python3", &actor).unwrap();
    fs::set_permissions(&actor, fs::Permissions::from_mode(0o700)).unwrap();
    let actor_script = f.root.join("actor.py");
    fs::write(&actor_script,r##"import os,pathlib,socket,sys,time
claim,other,ready,reattach,attached,change,changed=sys.argv[1:]
def report(path):
 with socket.socket(socket.AF_UNIX,socket.SOCK_STREAM) as peer:
  peer.connect('\0'+os.environ['SODA_PANE_SOCKET']);peer.sendall(pathlib.Path(path).read_bytes());return peer.makefile('rb').readline()
pathlib.Path(ready).write_bytes(report(claim))
while not pathlib.Path(reattach).exists():time.sleep(.01)
pathlib.Path(attached).write_bytes(report(claim))
while not pathlib.Path(change).exists():time.sleep(.01)
pathlib.Path(changed).write_bytes(report(other))
while True:time.sleep(.1)
"##).unwrap();
    let program = bin.join("copilot");
    fs::write(&program,r##"#!/usr/bin/python3
import json,os,pathlib,sys,time
root=pathlib.Path.cwd();args=sys.argv[1:]
if args and args[0]=='--resume':
 with (root/'resume-log').open('a') as out:out.write(json.dumps({'args':args,'cwd':str(root)})+'\n')
 while True:time.sleep(.1)
assert args==['--headless','--stdio','--no-auto-update']
assert os.environ.get('COPILOT_HOME')==str(root/'.copilot')
assert not any(k.startswith(('SODA_','SODACTL_')) for k in os.environ)
def read():
 hdr={}
 while True:
  line=sys.stdin.buffer.readline()
  if line==b'\r\n':break
  k,v=line.decode().split(':',1);hdr[k.lower()]=v.strip()
 return json.loads(sys.stdin.buffer.read(int(hdr['content-length'])))
def send(id,result):
 body=json.dumps({'jsonrpc':'2.0','id':id,'result':result}).encode();sys.stdout.buffer.write(('Content-Length: %d\r\n\r\n'%len(body)).encode()+body);sys.stdout.buffer.flush()
assert read()['method']=='connect'
if (root/'hold-good-connect').exists():
 (root/'good-connect-held').write_text('ready')
 while not (root/'release-good-connect').exists():time.sleep(.01)
if (root/'hold-connect').exists():
 (root/'connect-held').write_text('ready')
 while not (root/'release-connect').exists():time.sleep(.01)
send(1,{'ok':True,'protocolVersion':1,'version':'1.0'})
row=read();assert row['method']=='sessions.fork'
with (root/'fork-log').open('a') as out:out.write('fork\n')
new='22222222-2222-4222-8222-222222222222';send(2,{'sessionId':new})
row=read();assert row['method']=='session.resume' and row['params']['sessionId']==new and row['params']['workingDirectory']==str(root);send(3,{'sessionId':new})
row=read();assert row['method']=='session.metadata.setWorkingDirectory' and row['params']['sessionId']==new and row['params']['workingDirectory']==str(root)
send(4,{'workingDirectory':'/wrong' if (root/'bad-target').exists() else row['params']['workingDirectory']})
"##).unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o700)).unwrap();
    f.server
        .shared
        .operator_requests
        .set_launch_path_for_test(bin.into_os_string());
    f.server
        .shared
        .agent_usage
        .fixture_sources(Sources::new(Some(f.root.clone()), None, None));
    let ready = f.root.join("ready");
    let reattach = f.root.join("reattach");
    let attached = f.root.join("attached");
    let change = f.root.join("change");
    let changed = f.root.join("changed");
    let command = format!(
        "'{}' '{}' '{}' '{}' '{}' '{}' '{}' '{}' '{}'\n",
        actor.display(),
        actor_script.display(),
        claim_file.display(),
        other_file.display(),
        ready.display(),
        reattach.display(),
        attached.display(),
        change.display(),
        changed.display()
    );
    input(&mut screen, pane, run, &command).await;
    wait_for_file(&ready).await;
    assert_eq!(
        Reply::parse(&fs::read(&ready).unwrap()).unwrap(),
        Reply::ReportAccepted(claim.target)
    );
    let request = sodashitsu_agent_observation::Request::new(workspace, pane, run).unwrap();
    let shared = f.server.shared.clone();
    let caller = shared.agents.caller(f.secret()).unwrap();
    let target = shared.agents.bind(caller, request).unwrap();
    let old = shared.panes.binding_scope(target).await.unwrap();
    assert!(old.reported_origin().is_some());
    // Test-process peer has no pane ancestry: ordinary report acceptance remains separate from fork authority,
    // but it must retire the previous captured-origin scope.
    assert_eq!(
        invoke(&address, &claim).await,
        Reply::ReportAccepted(claim.target)
    );
    assert!(old.check_report().is_err());
    let caller = shared.agents.caller(f.secret()).unwrap();
    let target = shared.agents.bind(caller, request).unwrap();
    let unproved = shared.panes.binding_scope(target).await.unwrap();
    assert!(unproved.reported_origin().is_none());
    fs::write(&reattach, "").unwrap();
    wait_for_file(&attached).await;
    assert_eq!(
        Reply::parse(&fs::read(&attached).unwrap()).unwrap(),
        Reply::ReportAccepted(claim.target)
    );
    assert!(unproved.check_report().is_err());
    let target = json!({"workspace_id":workspace,"pane_id":pane,"run_id":run});
    let mut last = Value::Null;
    let preview = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            last = screen.call(METHOD, Some(target.clone())).await;
            if last["result"]["status"] == "available" {
                break last.clone();
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("Copilot preview: {last}"));
    assert_eq!(preview["result"]["engine"], "copilot");
    let mut start = target;
    start["preview_id"] = preview["result"]["preview_id"].clone();
    fs::write(f.root.join("bad-target"), "").unwrap();
    let bad = screen.call(LAUNCH, Some(start.clone())).await;
    assert_eq!(bad["result"]["status"], "outcome_unknown", "{bad}");
    assert!(!f.root.join("resume-log").exists());
    fs::remove_file(f.root.join("bad-target")).unwrap();
    let before: std::collections::BTreeSet<Uuid> = shared
        .panes
        .current()
        .unwrap()
        .snapshot()
        .workspaces
        .iter()
        .flat_map(|w| &w.tabs)
        .flat_map(|t| &t.panes)
        .map(|p| p.id)
        .collect();
    fs::write(f.root.join("hold-good-connect"), "").unwrap();
    let pending_good = screen.send_call(LAUNCH, Some(start.clone())).await;
    wait_for_file(&f.root.join("good-connect-held")).await;
    let after: Vec<Uuid> = shared
        .panes
        .current()
        .unwrap()
        .snapshot()
        .workspaces
        .iter()
        .flat_map(|w| &w.tabs)
        .flat_map(|t| &t.panes)
        .map(|p| p.id)
        .filter(|id| !before.contains(id))
        .collect();
    assert_eq!(after.len(), 1, "expected the staged child pane");
    let probe = shared.panes.graph_owner_for_test(after[0]).await.unwrap();
    let previous = probe.output_sequence().unwrap();
    let lease = shared.clients.register(&shared.auth, f.secret()).unwrap();
    let geometry = sodashitsu_pty::Geometry {
        cols: 101,
        rows: 39,
        pixel_width: 0,
        pixel_height: 0,
    };
    shared
        .panes
        .call(
            f.secret(),
            Operation::Resize(
                after[0],
                probe.run,
                lease.grant(&shared.auth).unwrap(),
                geometry,
            ),
        )
        .await
        .unwrap();
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            if probe.output_sequence().is_some_and(|now| now > previous) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("child output must change while Copilot connect is held");
    drop(probe);
    fs::write(f.root.join("release-good-connect"), "").unwrap();
    let good = screen.reply(pending_good).await;
    assert_eq!(good["result"]["status"], "launched", "{good}");
    drop(lease);
    wait_for_file(&f.root.join("resume-log")).await;
    let calls = fs::read_to_string(f.root.join("resume-log")).unwrap();
    let rows: Vec<Value> = calls
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["args"], json!(["--resume", NEW]));
    assert_eq!(rows[0]["cwd"], json!(f.root.to_str().unwrap()));
    fs::write(f.root.join("hold-connect"), "").unwrap();
    let pending = screen.send_call(LAUNCH, Some(start)).await;
    wait_for_file(&f.root.join("connect-held")).await;
    fs::write(&change, "").unwrap();
    wait_for_file(&changed).await;
    assert_eq!(
        Reply::parse(&fs::read(&changed).unwrap()).unwrap(),
        Reply::ReportAccepted(other_claim.target)
    );
    fs::write(f.root.join("release-connect"), "").unwrap();
    let result = screen.reply(pending).await;
    assert_ne!(result["result"]["status"], "launched", "{result}");
    assert_eq!(
        fs::read_to_string(f.root.join("fork-log"))
            .unwrap()
            .lines()
            .count(),
        2
    );
    assert_eq!(
        fs::read_to_string(f.root.join("resume-log"))
            .unwrap()
            .lines()
            .count(),
        1
    );
    screen.close().await;
    drop(address);
    f.finish().await;
}
