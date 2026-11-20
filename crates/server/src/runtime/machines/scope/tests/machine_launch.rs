use super::*;
use reqwest::StatusCode;
use serde_json::{Value, json};
use sodashitsu_tasks::{Id, extension_operator::State, machine_launch::PATH, operator::Activation};
use std::{fs, os::unix::fs::PermissionsExt, path::Path, sync::atomic::Ordering};

mod operator_edit_publication;
mod operator_exec;
mod operator_file_publication;
mod operator_git_publication;
mod operator_memory_publication;
mod operator_skill_publication;

const WAIT: Duration = Duration::from_secs(5);
const ENGINE: &str = r#"#!/usr/bin/python3
import json, os, sys
with open('launches', 'a') as record:
    record.write(json.dumps({'cwd': os.getcwd(), 'argv': sys.argv[1:], 'pid': os.getpid(),
                             'terminal': os.isatty(0) and os.isatty(1),
                             'pane': os.environ['SODA_PANE_ID'],
                             'run': os.environ['SODA_PANE_RUN_ID']}) + '\n')
os.execv('/bin/cat', ['/bin/cat'])
"#;

fn install_engine(a: &AgentHttpFixture) {
    let dir = a.root.join("bin");
    fs::create_dir(&dir).unwrap();
    let path = dir.join("codex");
    fs::write(&path, ENGINE).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    a.server
        .shared
        .operator_requests
        .set_launch_path_for_test(dir.into_os_string());
    install_operator_cli(a);
}

fn install_operator_cli(a: &AgentHttpFixture) {
    let installed = a.root.join("installed");
    fs::create_dir(&installed).unwrap();
    let companion = installed.join("sodactl");
    fs::copy("/bin/true", &companion).unwrap();
    a.server
        .shared
        .operator_requests
        .set_operator_cli_for_test(companion);
}

async fn post(a: &AgentHttpFixture, screen: Uuid, body: &Value, expected: StatusCode) -> Value {
    let response = a
        .client
        .post(format!("{}{PATH}", a.server.url()))
        .header("cookie", &a.cookie)
        .header("soda-connection-id", screen.to_string())
        .json(body)
        .send()
        .await
        .unwrap();
    let status = response.status();
    let reply = response.json::<Value>().await.unwrap();
    assert_eq!(status, expected, "{reply}");
    reply
}

fn launch(pin: &Pin, workspace: Uuid, request: &Value) -> Value {
    json!({"action":"launch", "operation_id":id(), "scope_id":pin.id(),
           "connection_id":pin.connection(), "workspace_id":workspace, "request_id":request})
}

fn status(launch: &Value) -> Value {
    json!({"action":"status", "operation_id":launch["operation_id"]})
}

async fn outcome(a: &AgentHttpFixture, screen: Uuid, operation: &Value) -> Value {
    tokio::time::timeout(WAIT, async {
        loop {
            let state = post(a, screen, &status(operation), StatusCode::OK).await;
            if state["state"] != "accepted" && state["state"] != "starting" {
                return state;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap()
}

async fn recorded(marker: &Path) -> Value {
    tokio::time::timeout(WAIT, async {
        loop {
            if let Ok(text) = fs::read_to_string(marker) {
                if let Some(line) = text.lines().next() {
                    if let Ok(record) = serde_json::from_str(line) {
                        return record;
                    }
                }
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn launch_machine_request_once_in_a_private_local_pty() {
    use sodashitsu_protocol::pane_invocation::Target as PaneTarget;
    use sodashitsu_tasks::machine_operator::project_read::Path as ProjectPath;

    let a = AgentHttpFixture::new().await;
    let (b, requests) = AgentHttpFixture::with_operator_requests().await;
    fs::write(b.root.join("project/notes.md"), "the B project").unwrap();
    install_engine(&a);
    let caller = caller(&a);
    let (mut socket, grant) = screen(&a, &caller).await;
    let (mut other_socket, other_grant) = screen(&a, &caller).await;
    let (link, mut owner) = attach(&b).await;
    let services = a.server.shared.machines.get().unwrap();
    let pin = services
        .scopes
        .open(&caller, &Epoch::new(id()).unwrap(), link.clone())
        .await
        .unwrap();
    let request_id = &requests[0]["request_id"];
    let operation = launch(&pin, b.workspace, request_id);
    let (started_before_install, install) =
        a.server.shared.panes.pause_next_operator_activation(true);
    let (_, finish_received, confirm_finish) = b
        .server
        .shared
        .extensions
        .tasks()
        .unwrap()
        .pause_machine_result_response(Id::parse(request_id.as_str().unwrap()).unwrap());
    let mut forged = operation.clone();
    forged["program"] = json!("/bin/sh");
    post(&a, grant.id(), &forged, StatusCode::BAD_REQUEST).await;
    let receipt = post(&a, grant.id(), &operation, StatusCode::ACCEPTED).await;
    assert_eq!(
        receipt,
        json!({"operation_id":operation["operation_id"], "request_id":request_id,
                              "state":"accepted"})
    );
    post(
        &a,
        other_grant.id(),
        &status(&operation),
        StatusCode::NOT_FOUND,
    )
    .await;
    post(
        &a,
        grant.id(),
        &launch(&pin, b.workspace, request_id),
        StatusCode::CONFLICT,
    )
    .await;
    tokio::time::timeout(WAIT, started_before_install)
        .await
        .unwrap()
        .unwrap();
    let cwd = a
        .config
        .state_dir
        .join("machine-work")
        .join(pin.peer().to_string())
        .join(b.workspace.to_string());
    let marker = cwd.join("launches");
    let engine = recorded(&marker).await;
    assert_eq!(engine["cwd"], cwd.to_str().unwrap());
    assert_eq!(
        fs::metadata(&cwd).unwrap().permissions().mode() & 0o777,
        0o700
    );
    assert_eq!(engine["terminal"], true);
    fs::write(cwd.join("notes.md"), "the A work directory").unwrap();
    let target = PaneTarget {
        pane_id: Uuid::parse_str(engine["pane"].as_str().unwrap()).unwrap(),
        run_id: Uuid::parse_str(engine["run"].as_str().unwrap()).unwrap(),
    };
    let current = prompt_reporter_for_pid(
        engine["pid"].as_u64().unwrap(),
        target.pane_id,
        target.run_id,
    )
    .await;
    let request =
        sodashitsu_protocol::pane_invocation::project_read::encode_request("notes.md").unwrap();
    let first_read = current.project_request(Some(&request));
    tokio::pin!(first_read);
    use sodashitsu_protocol::pane_invocation::{Failure, Operation, Reply};
    use sodashitsu_workspace_files::{
        GitDiffMode, git_worktree::WorktreeDiff, pane_git_worktree_diff::Selection,
    };
    let selected = Selection {
        mode: GitDiffMode::Staged,
        path: None,
    };
    let diff_body = selected.encode_request().unwrap();
    use sodashitsu_workspace_files::pane_git_history;
    let first_diff = current.project_exchange(Operation::ProjectGitWorktreeDiff, Some(&diff_body));
    tokio::pin!(first_diff);
    assert!(
        tokio::time::timeout(Duration::from_millis(150), &mut first_read)
            .await
            .is_err(),
        "the first CLI request must wait for the reserved PTY to attach"
    );
    assert!(
        tokio::time::timeout(Duration::from_millis(150), &mut first_diff)
            .await
            .is_err(),
        "Git diff must wait for the reserved PTY to attach"
    );
    assert!(
        tokio::time::timeout(
            Duration::from_millis(150),
            current.project_exchange(
                Operation::ProjectGitHistory,
                Some(pane_git_history::REQUEST)
            ),
        )
        .await
        .is_err(),
        "Git history must wait for the reserved PTY to attach"
    );
    let commit_body = sodashitsu_workspace_files::pane_git_commit_diff::Selection {
        commit_id: sodashitsu_workspace_files::GitObjectId::parse(&"2".repeat(40)).unwrap(),
        path: None,
    }
    .encode_request()
    .unwrap();
    assert!(
        tokio::time::timeout(
            Duration::from_millis(150),
            current.project_exchange(Operation::ProjectGitCommitDiff, Some(&commit_body)),
        )
        .await
        .is_err(),
        "Commit diff must wait for the reserved PTY to attach"
    );
    install.send(()).unwrap();
    let receipt = outcome(&a, grant.id(), &operation).await;
    assert_eq!(receipt["state"], "launched", "{receipt}");
    assert_eq!(
        post(&a, grant.id(), &operation, StatusCode::ACCEPTED).await,
        receipt
    );
    assert_eq!(engine["pane"], receipt["location"]["pane_id"]);
    assert_eq!(engine["run"], receipt["location"]["run_id"]);
    tokio::time::timeout(WAIT, finish_received)
        .await
        .unwrap()
        .unwrap();
    assert!(
        tokio::time::timeout(Duration::from_millis(150), &mut first_read)
            .await
            .is_err(),
        "the first CLI request must wait for the original finish acknowledgement"
    );
    assert!(
        tokio::time::timeout(Duration::from_millis(150), &mut first_diff)
            .await
            .is_err(),
        "Git diff must wait for the original finish acknowledgement"
    );
    assert!(
        tokio::time::timeout(
            Duration::from_millis(150),
            current.project_exchange(
                Operation::ProjectGitHistory,
                Some(pane_git_history::REQUEST)
            ),
        )
        .await
        .is_err(),
        "Git history must wait for the original finish acknowledgement"
    );
    assert!(
        tokio::time::timeout(
            Duration::from_millis(150),
            current.project_exchange(Operation::ProjectGitCommitDiff, Some(&commit_body)),
        )
        .await
        .is_err(),
        "Commit diff must wait for the original finish acknowledgement"
    );
    confirm_finish.send(()).unwrap();
    let (ack, result) = first_diff.await;
    assert_eq!(ack, Reply::Running(target));
    assert_eq!(
        selected.parse_reply(&result),
        Some(WorktreeDiff::NotRepository)
    );
    let (ack, body) = first_read.await;
    assert_eq!(
        ack,
        sodashitsu_protocol::pane_invocation::Reply::Running(target)
    );
    assert_eq!(
        sodashitsu_protocol::pane_invocation::project_read::parse_reply("notes.md", &body)
            .as_deref(),
        Some("the B project")
    );
    let path = || ProjectPath::parse("notes.md").unwrap();
    let broker = &a.server.shared.operator_requests;
    let reply = tokio::time::timeout(WAIT, async {
        loop {
            match broker.read_operator_project(target, path()).await {
                Ok(reply) => break reply,
                Err(Error::NotFound) => tokio::time::sleep(Duration::from_millis(10)).await,
                Err(error) => panic!("{error}"),
            }
        }
    })
    .await
    .unwrap();
    assert_eq!(reply.text(), "the B project");
    let (observed, release) = b
        .server
        .shared
        .extensions
        .tasks()
        .unwrap()
        .pause_next_operator_observation();
    let pending = tokio::spawn({
        let broker = broker.clone();
        async move { broker.read_operator_project(target, path()).await }
    });
    tokio::time::timeout(WAIT, observed).await.unwrap().unwrap();
    pending.abort();
    assert!(pending.await.unwrap_err().is_cancelled());
    let second = broker.project_access(target).unwrap();
    assert!(matches!(broker.project_access(target), Err(Error::Busy)));
    release.send(()).unwrap();
    drop(second);
    assert_eq!(
        broker
            .read_operator_project(target, path())
            .await
            .unwrap()
            .text(),
        "the B project"
    );
    let (retiring, finish_retirement) = services.relay.pause_next_retirement();
    assert_eq!(
        broker
            .read_operator_project(target, path())
            .await
            .unwrap()
            .text(),
        "the B project"
    );
    tokio::time::timeout(WAIT, retiring).await.unwrap().unwrap();
    let second = broker.project_access(target).unwrap();
    assert!(matches!(broker.project_access(target), Err(Error::Busy)));
    finish_retirement.send(()).unwrap();
    drop(second);
    for foreign in [
        PaneTarget {
            pane_id: a.pane,
            ..target
        },
        PaneTarget {
            run_id: a.run,
            ..target
        },
    ] {
        assert_eq!(
            broker
                .read_operator_project(foreign, path())
                .await
                .unwrap_err(),
            Error::NotFound
        );
    }
    let args = engine["argv"].as_array().unwrap();
    assert_eq!(args.len(), 5);
    assert_eq!(args[0], "--no-daemon");
    assert_eq!(args[1], "-c");
    assert_eq!(args[3], "--");
    assert!(
        args[4]
            .as_str()
            .unwrap()
            .ends_with("original operator instruction")
    );
    let saved = fs::read_to_string(a.config.state_dir.join("session.json")).unwrap();
    assert!(!saved.contains("original operator instruction"));
    assert!(!saved.contains(request_id.as_str().unwrap()));
    assert!(saved.contains(cwd.to_str().unwrap()));
    let rejected = launch(&pin, b.workspace, &json!(id()));
    post(&a, grant.id(), &rejected, StatusCode::ACCEPTED).await;
    let refused = outcome(&a, grant.id(), &rejected).await;
    assert_eq!(refused["state"], "failed");
    assert_eq!(refused["failure"], "project_changed");
    assert_eq!(fs::read_to_string(marker).unwrap().lines().count(), 1);
    other_socket.close(None).await.unwrap();
    socket.close(None).await.unwrap();
    tokio::time::timeout(WAIT, async {
        while grant.check().is_ok() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    post(
        &a,
        grant.id(),
        &status(&operation),
        StatusCode::UNAUTHORIZED,
    )
    .await;
    let last_seen = a.server.shared.auth.session_last_seen_for_test(&a.secret());
    assert_eq!(
        broker
            .read_operator_project(target, path())
            .await
            .unwrap()
            .text(),
        "the B project"
    );
    assert_eq!(
        a.server.shared.auth.session_last_seen_for_test(&a.secret()),
        last_seen
    );
    {
        use sodashitsu_protocol::pane_invocation::{Failure, Operation, Reply, project_read};
        use sodashitsu_workspace_files::{
            SearchMode, git_worktree::Changes, operator_search::Filter, pane_git_status,
            pane_listing, pane_search,
        };
        let valid = prompt_reporter(&a, target.pane_id, target.run_id).await;
        let normal = prompt_reporter(&a, a.pane, a.run).await;
        assert_eq!(
            normal.project_request(None).await.0,
            Reply::Rejected(Failure::StalePane)
        );
        let request = project_read::encode_request("notes.md").unwrap();
        let (ack, body) = valid.project_request(Some(&request)).await;
        assert_eq!(ack, Reply::Running(target));
        assert_eq!(
            project_read::parse_reply("notes.md", &body).as_deref(),
            Some("the B project")
        );
        let (ack, body) = valid.project_request(Some(b"{}\n")).await;
        assert_eq!(ack, Reply::Running(target));
        assert_eq!(
            Reply::parse(&body),
            Some(Reply::Rejected(Failure::InvalidRequest))
        );
        let root = pane_listing::path("").unwrap();
        let list = pane_listing::encode_request(&root).unwrap();
        assert_eq!(
            normal
                .project_exchange(Operation::ProjectList, None)
                .await
                .0,
            Reply::Rejected(Failure::StalePane)
        );
        let (ack, body) = valid
            .project_exchange(Operation::ProjectList, Some(&list))
            .await;
        assert_eq!(ack, Reply::Running(target));
        let listing = pane_listing::parse_reply(&root, &body).unwrap();
        let names = listing
            .entries()
            .iter()
            .map(|entry| entry.name().as_str())
            .collect::<Vec<_>>();
        assert!(names.contains(&"notes.md"));
        assert!(!names.contains(&"launches"));
        let filter = Filter::new("", "B project", SearchMode::Text, true).unwrap();
        let search = pane_search::encode_request(&filter).unwrap();
        assert_eq!(
            normal
                .project_exchange(Operation::ProjectSearch, None)
                .await
                .0,
            Reply::Rejected(Failure::StalePane)
        );
        let (ack, bytes) = valid
            .project_exchange(Operation::ProjectSearch, Some(&search))
            .await;
        assert_eq!(ack, Reply::Running(target));
        let search = pane_search::parse_reply(&filter, &bytes).unwrap();
        assert_eq!(search.matches().len(), 1);
        assert_eq!(search.matches()[0].path().as_str(), "notes.md");
        assert_eq!(*search.matches()[0].line(), Some(1));
        assert_eq!(
            normal
                .project_exchange(Operation::ProjectGitStatus, None)
                .await
                .0,
            Reply::Rejected(Failure::StalePane)
        );
        let (ack, bytes) = valid
            .project_exchange(Operation::ProjectGitStatus, Some(pane_git_status::REQUEST))
            .await;
        assert_eq!(ack, Reply::Running(target));
        assert_eq!(
            pane_git_status::parse_reply(&bytes),
            Some(Changes::NotRepository)
        );
        let (ack, bytes) = valid
            .project_exchange(
                Operation::ProjectGitStatus,
                Some(b"{\"version\":1,\"path\":\".\"}\n"),
            )
            .await;
        assert_eq!(ack, Reply::Running(target));
        assert_eq!(
            Reply::parse(&bytes),
            Some(Reply::Rejected(Failure::InvalidRequest))
        );
        use sodashitsu_workspace_files::{
            GitDiffMode, git_worktree::WorktreeDiff, pane_git_worktree_diff::Selection,
        };
        let selected = Selection {
            mode: GitDiffMode::Staged,
            path: None,
        };
        let body = selected.encode_request().unwrap();
        assert_eq!(
            normal
                .project_exchange(Operation::ProjectGitWorktreeDiff, None)
                .await
                .0,
            Reply::Rejected(Failure::StalePane)
        );
        let (ack, bytes) = valid
            .project_exchange(Operation::ProjectGitWorktreeDiff, Some(&body))
            .await;
        assert_eq!(ack, Reply::Running(target));
        assert_eq!(
            selected.parse_reply(&bytes),
            Some(WorktreeDiff::NotRepository)
        );
        let (ack, bytes) = valid
            .project_exchange(
                Operation::ProjectGitWorktreeDiff,
                Some(b"{\"version\":1,\"mode\":\"unstaged\",\"path\":\"../outside\"}\n"),
            )
            .await;
        assert_eq!(ack, Reply::Running(target));
        assert_eq!(
            Reply::parse(&bytes),
            Some(Reply::Rejected(Failure::InvalidRequest))
        );
        assert_eq!(
            normal
                .project_exchange(Operation::ProjectGitHistory, None)
                .await
                .0,
            Reply::Rejected(Failure::StalePane)
        );
        let (ack, bytes) = valid
            .project_exchange(
                Operation::ProjectGitHistory,
                Some(pane_git_history::REQUEST),
            )
            .await;
        assert_eq!(ack, Reply::Running(target));
        assert!(matches!(
            pane_git_history::parse_reply(&bytes),
            Some(sodashitsu_protocol::git_history::History::NotRepository)
        ));
        let (ack, bytes) = valid
            .project_exchange(
                Operation::ProjectGitHistory,
                Some(b"{\"version\":1,\"revision\":\"HEAD\"}\n"),
            )
            .await;
        assert_eq!(ack, Reply::Running(target));
        assert_eq!(
            Reply::parse(&bytes),
            Some(Reply::Rejected(Failure::InvalidRequest))
        );
        use sodashitsu_workspace_files::{GitObjectId, pane_git_commit_diff};
        let selected_commit = pane_git_commit_diff::Selection {
            commit_id: GitObjectId::parse(&"1".repeat(40)).unwrap(),
            path: None,
        };
        let body = selected_commit.encode_request().unwrap();
        assert_eq!(
            normal
                .project_exchange(Operation::ProjectGitCommitDiff, None)
                .await
                .0,
            Reply::Rejected(Failure::StalePane),
        );
        let (ack, bytes) = valid
            .project_exchange(Operation::ProjectGitCommitDiff, Some(&body))
            .await;
        assert_eq!(ack, Reply::Running(target));
        assert!(matches!(
            selected_commit.parse_reply(&bytes),
            Some(sodashitsu_protocol::git_diff::CommitDiff::NotRepository)
        ));
        let (ack, bytes) = valid
            .project_exchange(
                Operation::ProjectGitCommitDiff,
                Some(b"{\"version\":1,\"commit_id\":\"1111111111111111111111111111111111111111\",\"path\":null,\"revision\":\"HEAD\"}\n"),
            )
            .await;
        assert_eq!(ack, Reply::Running(target));
        assert_eq!(
            Reply::parse(&bytes),
            Some(Reply::Rejected(Failure::InvalidRequest))
        );
        let mut duplicate = request.clone();
        duplicate.extend_from_slice(&request);
        let (ack, body) = valid.project_request(Some(&duplicate)).await;
        assert_eq!(ack, Reply::Running(target));
        assert!(body.is_empty());
    }
    let (before_send, release_send) = services.relay.pause_next_before_send();
    let read = tokio::spawn({
        let broker = broker.clone();
        async move { broker.read_operator_project(target, path()).await }
    });
    tokio::time::timeout(WAIT, before_send)
        .await
        .unwrap()
        .unwrap();
    let (mut stop_socket, stop_grant) = screen(&a, &caller).await;
    a.server
        .shared
        .panes
        .call(
            a.secret(),
            crate::runtime::panes::Operation::Stop(target.pane_id, target.run_id, stop_grant),
        )
        .await
        .unwrap();
    assert_eq!(read.await.unwrap().unwrap_err(), Error::Closed);
    let (ack, result) = current
        .project_exchange(Operation::ProjectGitWorktreeDiff, Some(&diff_body))
        .await;
    assert!(matches!(
        ack,
        Reply::Rejected(Failure::StalePane | Failure::Unauthorized)
    ));
    assert!(result.is_empty());
    let (ack, result) = current
        .project_exchange(
            Operation::ProjectGitHistory,
            Some(pane_git_history::REQUEST),
        )
        .await;
    assert!(matches!(
        ack,
        Reply::Rejected(Failure::StalePane | Failure::Unauthorized)
    ));
    assert!(result.is_empty());
    let (ack, bytes) = current
        .project_exchange(Operation::ProjectGitCommitDiff, Some(&commit_body))
        .await;
    assert!(matches!(
        ack,
        Reply::Rejected(Failure::StalePane | Failure::Unauthorized)
    ));
    assert!(bytes.is_empty());
    let (mut read_b, release_b) = b
        .server
        .shared
        .extensions
        .tasks()
        .unwrap()
        .pause_next_operator_observation();
    let (retiring, release_retirement) = services.relay.pause_next_retirement();
    release_send.send(()).unwrap();
    tokio::time::timeout(WAIT, async {
        tokio::select! { biased;
            _ = &mut read_b => panic!("B read was started after A's run stopped"),
            retired = retiring => retired.unwrap(),
        }
    })
    .await
    .unwrap();
    release_retirement.send(()).unwrap();
    release_b.send(()).unwrap();
    stop_socket.close(None).await.unwrap();
    link.stop();
    assert!(owner.wait().await.complete);
    assert!(broker.read_operator_project(target, path()).await.is_err());
    a.finish().await;
    b.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn machine_launch_refuses_unusable_companion_with_path_and_cwd_decoys() {
    use std::os::unix::fs::{DirBuilderExt, symlink};

    for condition in ["missing", "symlink", "non-executable"] {
        let a = AgentHttpFixture::new().await;
        let (b, requests) = AgentHttpFixture::with_operator_requests().await;
        install_engine(&a);
        let installed = a.root.join("installed/sodactl");
        let path_decoy = a.root.join("bin/sodactl");
        let decoy_record = a.root.join("decoy-started");
        let body = format!("#!/bin/sh\n: > '{}'\n", decoy_record.display());
        fs::write(&path_decoy, &body).unwrap();
        fs::set_permissions(&path_decoy, fs::Permissions::from_mode(0o700)).unwrap();
        match condition {
            "missing" => fs::remove_file(&installed).unwrap(),
            "symlink" => {
                fs::remove_file(&installed).unwrap();
                symlink(&path_decoy, &installed).unwrap();
            }
            "non-executable" => {
                fs::set_permissions(&installed, fs::Permissions::from_mode(0o600)).unwrap();
            }
            _ => unreachable!(),
        }
        let caller = caller(&a);
        let (mut socket, grant) = screen(&a, &caller).await;
        let (link, mut owner) = attach(&b).await;
        let services = a.server.shared.machines.get().unwrap();
        let pin = services
            .scopes
            .open(&caller, &Epoch::new(id()).unwrap(), link.clone())
            .await
            .unwrap();
        let cwd = a
            .config
            .state_dir
            .join("machine-work")
            .join(pin.peer().to_string())
            .join(b.workspace.to_string());
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&cwd)
            .unwrap();
        fs::copy(&path_decoy, cwd.join("sodactl")).unwrap();
        let request_id = &requests[0]["request_id"];
        let (_, reported, finish) = b
            .server
            .shared
            .extensions
            .tasks()
            .unwrap()
            .pause_machine_result_response(Id::parse(request_id.as_str().unwrap()).unwrap());
        let operation = launch(&pin, b.workspace, request_id);
        post(&a, grant.id(), &operation, StatusCode::ACCEPTED).await;
        let result = outcome(&a, grant.id(), &operation).await;
        assert_eq!(
            result["failure"], "engine_unavailable",
            "{condition}: {result}"
        );
        assert_eq!(
            tokio::time::timeout(WAIT, reported).await.unwrap().unwrap(),
            Activation::Failed(sodashitsu_tasks::operator::LaunchFailure::EngineUnavailable),
            "{condition}",
        );
        finish.send(()).unwrap();
        assert!(
            !cwd.join("launches").exists() && !decoy_record.exists(),
            "{condition}"
        );
        let created = a
            .client
            .post(format!("{}/api/v1/workspaces", a.server.url()))
            .header("cookie", &a.cookie)
            .json(&json!({"cwd": a.root, "shell": "/bin/cat"}))
            .send()
            .await
            .unwrap();
        assert_eq!(created.status(), StatusCode::CREATED);
        let created: Value = created.json().await.unwrap();
        let pane = Uuid::parse_str(created["pane_id"].as_str().unwrap()).unwrap();
        assert_ne!(pane, a.pane);
        let ordinary = a
            .server
            .shared
            .panes
            .call(a.secret(), crate::runtime::panes::Operation::Status(pane))
            .await
            .unwrap();
        assert_eq!(ordinary["status"], "running");
        link.stop();
        assert!(owner.wait().await.complete);
        socket.close(None).await.unwrap();
        a.finish().await;
        b.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn machine_launch_records_unknown_after_b_commits_and_does_not_replay() {
    let a = AgentHttpFixture::new().await;
    let (b, requests) = AgentHttpFixture::with_operator_requests().await;
    install_engine(&a);
    let caller = caller(&a);
    let (mut socket, grant) = screen(&a, &caller).await;
    let (link, mut owner) = attach(&b).await;
    let services = a.server.shared.machines.get().unwrap();
    let pin = services
        .scopes
        .open(&caller, &Epoch::new(id()).unwrap(), link.clone())
        .await
        .unwrap();
    let request_id = &requests[0]["request_id"];
    let lost = launch(&pin, b.workspace, request_id);
    let (attempts, committed, resume) = b
        .server
        .shared
        .extensions
        .tasks()
        .unwrap()
        .pause_machine_claim_response(Id::parse(request_id.as_str().unwrap()).unwrap());
    post(&a, grant.id(), &lost, StatusCode::ACCEPTED).await;
    assert_eq!(
        tokio::time::timeout(WAIT, committed)
            .await
            .unwrap()
            .unwrap(),
        (State::Claimed, false)
    );
    link.stop();
    let unknown = outcome(&a, grant.id(), &lost).await;
    assert_eq!(unknown["state"], "unknown");
    assert!(unknown.get("location").is_none());
    assert!(!a.config.state_dir.join("machine-work").exists());
    let _ = resume.send(());
    assert!(owner.wait().await.complete);
    test_client::detached(&b.server, pin.realm()).await;
    let (next, mut next_owner) = attach(&b).await;
    services
        .scopes
        .resume(pin.id(), next.clone())
        .await
        .unwrap();
    let current = services.scopes.pin(&caller, pin.id()).unwrap();
    post(
        &a,
        grant.id(),
        &launch(&current, b.workspace, request_id),
        StatusCode::CONFLICT,
    )
    .await;
    assert_eq!(
        post(&a, grant.id(), &status(&lost), StatusCode::OK).await,
        unknown
    );
    assert_eq!(attempts.load(Ordering::Acquire), 1);
    next.stop();
    assert!(next_owner.wait().await.complete);
    socket.close(None).await.unwrap();
    a.finish().await;
    b.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn machine_launch_checks_b_again_after_local_workspace_publication() {
    use crate::runtime::storage::OperatorRoutingPoint;

    let a = AgentHttpFixture::new().await;
    let (b, requests) = AgentHttpFixture::with_operator_requests().await;
    install_engine(&a);
    let caller = caller(&a);
    let (mut socket, grant) = screen(&a, &caller).await;
    let (link, mut owner) = attach(&b).await;
    let services = a.server.shared.machines.get().unwrap();
    let pin = services
        .scopes
        .open(&caller, &Epoch::new(id()).unwrap(), link.clone())
        .await
        .unwrap();
    let operation = launch(&pin, b.workspace, &requests[0]["request_id"]);
    let (saved, continue_launch) = a
        .server
        .shared
        .files
        .pause_operator_routing(OperatorRoutingPoint::BeforeRelease);
    post(&a, grant.id(), &operation, StatusCode::ACCEPTED).await;
    tokio::time::timeout(WAIT, saved).await.unwrap().unwrap();
    assert_eq!(
        post(&a, grant.id(), &status(&operation), StatusCode::OK).await["state"],
        "starting"
    );
    let project = b.root.join("project");
    fs::rename(&project, b.root.join("previous-project")).unwrap();
    fs::create_dir(project).unwrap();
    continue_launch.send(()).unwrap();
    let result = outcome(&a, grant.id(), &operation).await;
    assert_eq!(result["state"], "failed");
    assert_eq!(result["failure"], "project_changed");
    assert!(
        !a.config
            .state_dir
            .join("machine-work")
            .join(pin.peer().to_string())
            .join(b.workspace.to_string())
            .join("launches")
            .exists()
    );
    post(
        &a,
        grant.id(),
        &launch(&pin, b.workspace, &requests[0]["request_id"]),
        StatusCode::CONFLICT,
    )
    .await;
    link.stop();
    assert!(owner.wait().await.complete);
    socket.close(None).await.unwrap();
    a.finish().await;
    b.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn machine_launch_cancels_if_the_approving_screen_closes_before_commit() {
    use crate::runtime::storage::OperatorRoutingPoint;

    let a = AgentHttpFixture::new().await;
    let (b, requests) = AgentHttpFixture::with_operator_requests().await;
    install_engine(&a);
    let caller = caller(&a);
    let (mut socket, grant) = screen(&a, &caller).await;
    let (link, mut owner) = attach(&b).await;
    let services = a.server.shared.machines.get().unwrap();
    let pin = services
        .scopes
        .open(&caller, &Epoch::new(id()).unwrap(), link.clone())
        .await
        .unwrap();
    let operation = launch(&pin, b.workspace, &requests[0]["request_id"]);
    let (saved, continue_launch) = a
        .server
        .shared
        .files
        .pause_operator_routing(OperatorRoutingPoint::BeforeRelease);
    post(&a, grant.id(), &operation, StatusCode::ACCEPTED).await;
    tokio::time::timeout(WAIT, saved).await.unwrap().unwrap();
    assert_eq!(
        post(&a, grant.id(), &status(&operation), StatusCode::OK).await["state"],
        "starting"
    );
    let snapshot = a.server.shared.panes.source().current().unwrap();
    let workspace = snapshot
        .snapshot()
        .workspaces
        .iter()
        .find(|item| item.id != a.workspace)
        .unwrap();
    let pane = &workspace.tabs[0].panes[0];
    let start = format!("{}/api/v1/panes/{}/start", a.server.url(), pane.id);
    socket.close(None).await.unwrap();
    tokio::time::timeout(WAIT, async {
        while grant.check().is_ok() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    continue_launch.send(()).unwrap();
    post(
        &a,
        grant.id(),
        &status(&operation),
        StatusCode::UNAUTHORIZED,
    )
    .await;
    tokio::time::timeout(WAIT, async {
        loop {
            let response = a
                .client
                .post(&start)
                .header("cookie", &a.cookie)
                .send()
                .await
                .unwrap();
            if response.status() == StatusCode::OK {
                break;
            }
            assert_eq!(response.status(), StatusCode::CONFLICT);
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    let marker = a
        .config
        .state_dir
        .join("machine-work")
        .join(pin.peer().to_string())
        .join(b.workspace.to_string())
        .join("launches");
    assert!(!marker.exists());
    link.stop();
    assert!(owner.wait().await.complete);
    a.finish().await;
    b.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn machine_launch_refuses_lost_privacy_at_the_last_pty_boundary() {
    let a = AgentHttpFixture::new().await;
    let (b, requests) = AgentHttpFixture::with_operator_requests().await;
    install_engine(&a);
    let caller = caller(&a);
    let (mut socket, grant) = screen(&a, &caller).await;
    let (link, mut owner) = attach(&b).await;
    let services = a.server.shared.machines.get().unwrap();
    let pin = services
        .scopes
        .open(&caller, &Epoch::new(id()).unwrap(), link.clone())
        .await
        .unwrap();
    let machine_root = a.config.state_dir.join("machine-work");
    let cwd = machine_root
        .join(pin.peer().to_string())
        .join(b.workspace.to_string());
    for (row, changed) in requests.iter().zip([&cwd, &machine_root]) {
        let operation = launch(&pin, b.workspace, &row["request_id"]);
        let (before_spawn, proceed) = a.server.shared.panes.pause_next_operator_activation(false);
        post(&a, grant.id(), &operation, StatusCode::ACCEPTED).await;
        tokio::time::timeout(WAIT, before_spawn)
            .await
            .unwrap()
            .unwrap();
        fs::set_permissions(changed, fs::Permissions::from_mode(0o755)).unwrap();
        proceed.send(()).unwrap();
        let result = outcome(&a, grant.id(), &operation).await;
        fs::set_permissions(changed, fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(
            result["state"], "failed",
            "working directory or ancestor became public: {result}"
        );
        assert_eq!(result["failure"], "project_changed");
        assert!(!cwd.join("launches").exists());
    }
    link.stop();
    assert!(owner.wait().await.complete);
    socket.close(None).await.unwrap();
    a.finish().await;
    b.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn machine_launch_keeps_the_a_result_and_never_replays_a_b_result_with_a_lost_reply() {
    let a = AgentHttpFixture::new().await;
    let (b, requests) = AgentHttpFixture::with_operator_requests().await;
    install_engine(&a);
    let caller = caller(&a);
    let (mut socket, grant) = screen(&a, &caller).await;
    let (link, mut owner) = attach(&b).await;
    let service = a.server.shared.machines.get().unwrap();
    let pin = service
        .scopes
        .open(&caller, &Epoch::new(id()).unwrap(), link.clone())
        .await
        .unwrap();
    let request_id = &requests[0]["request_id"];
    let operation = launch(&pin, b.workspace, request_id);
    let (attempts, committed, reply) = b
        .server
        .shared
        .extensions
        .tasks()
        .unwrap()
        .pause_machine_result_response(Id::parse(request_id.as_str().unwrap()).unwrap());
    post(&a, grant.id(), &operation, StatusCode::ACCEPTED).await;
    let Activation::Launched(location) = tokio::time::timeout(WAIT, committed)
        .await
        .unwrap()
        .unwrap()
    else {
        panic!("B must receive the attached A run");
    };
    let receipt = outcome(&a, grant.id(), &operation).await;
    assert_eq!(receipt["state"], "launched");
    assert_eq!(
        receipt["location"]["run_id"],
        location.run.as_uuid().to_string()
    );
    assert_eq!(
        receipt["location"]["pane_id"],
        location.pane.as_uuid().to_string()
    );

    link.stop();
    let _ = reply.send(());
    assert!(owner.wait().await.complete);
    test_client::detached(&b.server, pin.realm()).await;
    let (next, mut next_owner) = attach(&b).await;
    service.scopes.resume(pin.id(), next.clone()).await.unwrap();
    let renewed = service.scopes.pin(&caller, pin.id()).unwrap();
    assert_ne!(renewed.connection(), pin.connection());
    let list = sodashitsu_tasks::machine_operator::Request::List {
        workspace_id: Id::parse(&b.workspace.to_string()).unwrap(),
        after_request_id: None,
    };
    assert!(
        service
            .relay
            .operator(&renewed, &caller, &list, None)
            .await
            .is_ok()
    );
    assert_eq!(
        post(&a, grant.id(), &status(&operation), StatusCode::OK).await,
        receipt
    );
    assert_eq!(attempts.load(Ordering::Acquire), 1);
    next.stop();
    assert!(next_owner.wait().await.complete);
    socket.close(None).await.unwrap();
    a.finish().await;
    b.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn machine_launch_reports_a_committed_result_after_the_approving_screen_closes() {
    let a = AgentHttpFixture::new().await;
    let (b, requests) = AgentHttpFixture::with_operator_requests().await;
    install_engine(&a);
    let caller = caller(&a);
    let (mut socket, grant) = screen(&a, &caller).await;
    let (link, mut owner) = attach(&b).await;
    let service = a.server.shared.machines.get().unwrap();
    let pin = service
        .scopes
        .open(&caller, &Epoch::new(id()).unwrap(), link.clone())
        .await
        .unwrap();
    let request_id = &requests[0]["request_id"];
    let operation = launch(&pin, b.workspace, request_id);
    let (attempts, result, release_reply) = b
        .server
        .shared
        .extensions
        .tasks()
        .unwrap()
        .pause_machine_result_response(Id::parse(request_id.as_str().unwrap()).unwrap());
    let (before_spawn, proceed) = a.server.shared.panes.pause_next_operator_activation(false);
    post(&a, grant.id(), &operation, StatusCode::ACCEPTED).await;
    tokio::time::timeout(WAIT, before_spawn)
        .await
        .unwrap()
        .unwrap();
    socket.close(None).await.unwrap();
    tokio::time::timeout(WAIT, async {
        while grant.check().is_ok() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    proceed.send(()).unwrap();
    assert!(matches!(
        tokio::time::timeout(WAIT, result).await.unwrap().unwrap(),
        Activation::Launched(_)
    ));
    release_reply.send(()).unwrap();
    assert_eq!(attempts.load(Ordering::Acquire), 1);
    post(
        &a,
        grant.id(),
        &status(&operation),
        StatusCode::UNAUTHORIZED,
    )
    .await;
    use crate::{auth::Command, runtime::auth_command};
    use sodashitsu_protocol::pane_invocation::{Failure, Operation, Reply, Target as PaneTarget};
    use sodashitsu_workspace_files::pane_git_history;
    let marker = a
        .config
        .state_dir
        .join("machine-work")
        .join(pin.peer().to_string())
        .join(b.workspace.to_string())
        .join("launches");
    let engine = recorded(&marker).await;
    let target = PaneTarget {
        pane_id: Uuid::parse_str(engine["pane"].as_str().unwrap()).unwrap(),
        run_id: Uuid::parse_str(engine["run"].as_str().unwrap()).unwrap(),
    };
    let current = prompt_reporter_for_pid(
        engine["pid"].as_u64().unwrap(),
        target.pane_id,
        target.run_id,
    )
    .await;
    let (ack, body) = current
        .project_exchange(
            Operation::ProjectGitHistory,
            Some(pane_git_history::REQUEST),
        )
        .await;
    assert_eq!(ack, Reply::Running(target));
    assert!(matches!(
        pane_git_history::parse_reply(&body),
        Some(sodashitsu_protocol::git_history::History::NotRepository)
    ));
    let chosen = sodashitsu_workspace_files::pane_git_commit_diff::Selection {
        commit_id: sodashitsu_workspace_files::GitObjectId::parse(&"1".repeat(40)).unwrap(),
        path: None,
    };
    let request = chosen.encode_request().unwrap();
    let (ack, body) = current
        .project_exchange(Operation::ProjectGitCommitDiff, Some(&request))
        .await;
    assert_eq!(ack, Reply::Running(target));
    assert!(matches!(
        chosen.parse_reply(&body),
        Some(sodashitsu_protocol::git_diff::CommitDiff::NotRepository)
    ));
    auth_command(
        &a.server.shared.auth,
        Command::Logout {
            session_id: caller.session(),
        },
    )
    .await
    .unwrap();
    let (ack, body) = current
        .project_exchange(
            Operation::ProjectGitHistory,
            Some(pane_git_history::REQUEST),
        )
        .await;
    assert!(matches!(
        ack,
        Reply::Rejected(Failure::StalePane | Failure::Unauthorized)
    ));
    assert!(body.is_empty());

    let (ack, body) = current
        .project_exchange(Operation::ProjectGitCommitDiff, Some(&request))
        .await;
    assert!(matches!(
        ack,
        Reply::Rejected(Failure::StalePane | Failure::Unauthorized)
    ));
    assert!(body.is_empty());
    link.stop();
    assert!(owner.wait().await.complete);
    a.finish().await;
    b.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn actual_link_revocation_is_ordered_with_the_pty_body_and_blocks_enter() {
    use crate::runtime::panes::{Operation as PaneOperation, PromptReadiness, PromptScope};
    use sodashitsu_protocol::agent_report::{Engine, Event, InputActivity, SessionId, Source};
    use sodashitsu_pty::InputWrite;
    use sodashitsu_tasks::operator::Location;

    let a = AgentHttpFixture::new().await;
    let b = AgentHttpFixture::with_project().await;
    let caller = caller(&a);
    let (link, mut peer) = attach(&b).await;
    let pin = a
        .server
        .shared
        .machines
        .get()
        .unwrap()
        .scopes
        .open(&caller, &Epoch::new(id()).unwrap(), link.clone())
        .await
        .unwrap();
    let panes = &a.server.shared.panes;
    let document = panes.current().unwrap();
    let workspace = document
        .snapshot()
        .workspaces
        .iter()
        .find(|item| item.id == a.workspace)
        .unwrap();
    let tab = workspace
        .tabs
        .iter()
        .find(|tab| tab.panes.iter().any(|pane| pane.id == a.pane))
        .unwrap();
    let ident = |value: Uuid| Id::parse(&value.to_string()).unwrap();
    let scope = PromptScope::new(
        Location {
            workspace: ident(a.workspace),
            tab: ident(tab.id),
            pane: ident(a.pane),
            run: ident(a.run),
        },
        Engine::Claude,
        caller,
        pin,
        std::time::Instant::now() + WAIT,
    )
    .unwrap();
    let session = SessionId::parse("held-link-test").unwrap();
    let reporter = prompt_reporter(&a, a.pane, a.run).await;
    reporter
        .send(Event::Start {
            engine: Engine::Claude,
            session: session.clone(),
            source: Source::Startup,
        })
        .await;
    reporter
        .send(Event::InputActivity {
            engine: Engine::Claude,
            session: session.clone(),
            state: InputActivity::Waiting,
        })
        .await;
    let generation = panes
        .prompt_agent(scope.clone())
        .await
        .unwrap()
        .waiting
        .unwrap();
    let (entered, holding) = tokio::sync::oneshot::channel();
    let (release, resume) = std::sync::mpsc::channel();
    scope.before_pty_write_for_test(Box::new(move || {
        let _ = entered.send(());
        resume.recv_timeout(WAIT).unwrap();
    }));
    let body = "body held to link";
    let pending = panes
        .submit_prompt(
            scope.clone(),
            session,
            PromptReadiness {
                generation,
                observed: None,
            },
            format!("{body}\r").into_bytes(),
            std::future::ready(Ok(())),
        )
        .await
        .unwrap();
    tokio::time::timeout(WAIT, holding).await.unwrap().unwrap();

    let (entered, stopping) = tokio::sync::oneshot::channel();
    let mut revoked = tokio::task::spawn_blocking(move || {
        let _ = entered.send(());
        link.stop();
    });
    tokio::time::timeout(WAIT, stopping).await.unwrap().unwrap();
    let stopped_early = tokio::time::timeout(Duration::from_millis(40), &mut revoked).await;
    release.send(()).unwrap();
    assert!(
        stopped_early.is_err(),
        "link stop completed before the protected syscall"
    );
    tokio::time::timeout(WAIT, revoked).await.unwrap().unwrap();
    assert_eq!(
        tokio::time::timeout(WAIT, pending.wait()).await.unwrap(),
        InputWrite::Partial(body.len())
    );
    let visible = panes
        .call(a.secret(), PaneOperation::Info(a.pane))
        .await
        .unwrap();
    let screen = visible["terminal"]["screen"].as_array().unwrap();
    assert_eq!(
        screen
            .iter()
            .filter(|line| line.as_str().is_some_and(|line| line.contains(body)))
            .count(),
        1
    );
    assert!(peer.wait().await.complete);
    a.finish().await;
    b.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_prompt_pane_accepts_only_the_current_waiting_observation() {
    use crate::runtime::panes::{Operation as PaneOperation, PromptReadiness, PromptScope};
    use sodashitsu_protocol::agent_report::{Engine, Event, InputActivity, SessionId, Source};
    use sodashitsu_pty::InputWrite;
    use sodashitsu_tasks::operator::Location;

    let a = AgentHttpFixture::new().await;
    let b = AgentHttpFixture::with_project().await;
    let caller = caller(&a);
    let (_screen, grant) = screen(&a, &caller).await;
    let (link, mut peer) = attach(&b).await;
    let pin = a
        .server
        .shared
        .machines
        .get()
        .unwrap()
        .scopes
        .open(&caller, &Epoch::new(id()).unwrap(), link.clone())
        .await
        .unwrap();
    let panes = &a.server.shared.panes;
    let secret = a.secret();
    let reporters = prompt_reporter(&a, a.pane, a.run).await;
    let ident = |value: Uuid| Id::parse(&value.to_string()).unwrap();
    let document = panes.current().unwrap();
    let workspace = document
        .snapshot()
        .workspaces
        .iter()
        .find(|item| item.id == a.workspace)
        .unwrap();
    let tab = workspace
        .tabs
        .iter()
        .find(|tab| tab.panes.iter().any(|pane| pane.id == a.pane))
        .unwrap();
    let location = Location {
        workspace: ident(a.workspace),
        tab: ident(tab.id),
        pane: ident(a.pane),
        run: ident(a.run),
    };
    let scope = PromptScope::new(
        location,
        Engine::Claude,
        caller,
        pin,
        std::time::Instant::now() + Duration::from_secs(60),
    )
    .unwrap();
    let session = || SessionId::parse("pty-agent-test").unwrap();
    let ready = || Event::InputActivity {
        engine: Engine::Claude,
        session: session(),
        state: InputActivity::Waiting,
    };
    assert!(
        panes
            .prompt_agent(scope.clone())
            .await
            .unwrap()
            .session
            .is_none()
    );
    reporters
        .send(Event::Start {
            engine: Engine::Claude,
            session: session(),
            source: Source::Startup,
        })
        .await;
    reporters.send(ready()).await;
    let first = panes.prompt_agent(scope.clone()).await.unwrap();
    assert!(first.run.is_current());
    let old = first.waiting.unwrap();
    panes
        .call(
            secret.clone(),
            PaneOperation::Input(a.pane, a.run, grant.clone(), b"manual\n".to_vec()),
        )
        .await
        .unwrap();
    assert!(matches!(
        panes
            .submit_prompt(
                scope.clone(),
                session(),
                PromptReadiness {
                    generation: old,
                    observed: None
                },
                b"do not type\r".to_vec(),
                std::future::ready(Ok(()))
            )
            .await,
        Err(Error::Conflict)
    ));

    reporters.send(ready()).await;
    let now = panes
        .prompt_agent(scope.clone())
        .await
        .unwrap()
        .waiting
        .unwrap();
    let fixed = b"one tracked instruction\r";
    let pending = panes
        .submit_prompt(
            scope.clone(),
            session(),
            PromptReadiness {
                generation: now,
                observed: None,
            },
            fixed.to_vec(),
            std::future::ready(Ok(())),
        )
        .await
        .unwrap();
    assert_eq!(
        tokio::time::timeout(WAIT, pending.wait()).await.unwrap(),
        InputWrite::Written(fixed.len())
    );
    assert!(matches!(
        panes
            .submit_prompt(
                scope.clone(),
                session(),
                PromptReadiness {
                    generation: now,
                    observed: None
                },
                fixed.to_vec(),
                std::future::ready(Ok(()))
            )
            .await,
        Err(Error::Conflict)
    ));

    reporters.send(ready()).await;
    let current = panes
        .prompt_agent(scope.clone())
        .await
        .unwrap()
        .waiting
        .unwrap();
    let (checking, observed) = tokio::sync::oneshot::channel();
    let (release, resume) = tokio::sync::oneshot::channel::<()>();
    let in_flight = {
        let panes = panes.clone();
        let scope = scope.clone();
        let session = session();
        tokio::spawn(async move {
            panes
                .submit_prompt(
                    scope,
                    session,
                    PromptReadiness {
                        generation: current,
                        observed: None,
                    },
                    fixed.to_vec(),
                    async move {
                        let _ = checking.send(());
                        let _ = resume.await;
                        Ok(())
                    },
                )
                .await
        })
    };
    tokio::time::timeout(WAIT, observed).await.unwrap().unwrap();
    // Manual input must complete even while the verification is pending.
    panes
        .call(
            secret.clone(),
            PaneOperation::Input(a.pane, a.run, grant.clone(), b"manual again\n".to_vec()),
        )
        .await
        .unwrap();
    assert!(matches!(in_flight.await.unwrap(), Err(Error::Conflict)));
    assert!(release.send(()).is_err());

    reporters.send(ready()).await;
    let current = panes
        .prompt_agent(scope.clone())
        .await
        .unwrap()
        .waiting
        .unwrap();
    let (checking, observed) = tokio::sync::oneshot::channel();
    let (release, resume) = tokio::sync::oneshot::channel();
    let in_flight = {
        let panes = panes.clone();
        let scope = scope.clone();
        let session = session();
        tokio::spawn(async move {
            panes
                .submit_prompt(
                    scope,
                    session,
                    PromptReadiness {
                        generation: current,
                        observed: None,
                    },
                    fixed.to_vec(),
                    async move {
                        let _ = checking.send(());
                        resume.await.unwrap();
                        Ok(())
                    },
                )
                .await
        })
    };
    tokio::time::timeout(WAIT, observed).await.unwrap().unwrap();
    reporters
        .send(Event::Start {
            engine: Engine::Claude,
            session: SessionId::parse("other-thread").unwrap(),
            source: Source::Resume,
        })
        .await;
    release.send(()).unwrap();
    assert!(matches!(in_flight.await.unwrap(), Err(Error::Conflict)));
    // Both changes can happen between polls. Returning to the original
    // session must not make this run's follow-up eligible again.
    reporters
        .send(Event::Start {
            engine: Engine::Claude,
            session: session(),
            source: Source::Resume,
        })
        .await;
    reporters.send(ready()).await;
    assert!(matches!(
        panes.prompt_agent(scope.clone()).await,
        Err(Error::Conflict)
    ));
    link.stop();
    assert!(peer.wait().await.complete);
    assert!(panes.prompt_agent(scope).await.is_err());
    a.finish().await;
    b.finish().await;
}

struct PromptReporter {
    socket: tokio::net::unix::SocketAddr,
    target: sodashitsu_protocol::pane_invocation::Target,
    capability: sodashitsu_protocol::pane_invocation::Capability,
}

impl PromptReporter {
    async fn project_request(
        &self,
        body: Option<&[u8]>,
    ) -> (sodashitsu_protocol::pane_invocation::Reply, Vec<u8>) {
        self.project_exchange(
            sodashitsu_protocol::pane_invocation::Operation::ProjectRead,
            body,
        )
        .await
    }

    async fn project_exchange(
        &self,
        operation: sodashitsu_protocol::pane_invocation::Operation,
        body: Option<&[u8]>,
    ) -> (sodashitsu_protocol::pane_invocation::Reply, Vec<u8>) {
        use sodashitsu_protocol::pane_invocation::{Capability, Reply, Request};
        use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
        let mut request = Request::status(self.target, Capability::new(*self.capability.bytes()));
        let timeout = if matches!(
            &operation,
            sodashitsu_protocol::pane_invocation::Operation::ProjectEditSave
                | sodashitsu_protocol::pane_invocation::Operation::ProjectMemoryWrite
        ) {
            sodashitsu_protocol::pane_invocation::project_read::EXCHANGE_TIMEOUT
                + Duration::from_secs(1)
        } else {
            WAIT
        };
        request.operation = operation;
        tokio::time::timeout(timeout, async {
            let socket = tokio::net::UnixStream::connect_addr(&self.socket)
                .await
                .unwrap();
            let (read, mut write) = socket.into_split();
            let mut reader = BufReader::new(read);
            write.write_all(&request.encode()).await.unwrap();
            let mut line = Vec::new();
            reader.read_until(b'\n', &mut line).await.unwrap();
            let ack = Reply::parse(&line).unwrap();
            if let (Reply::Running(_), Some(body)) = (ack, body) {
                write.write_all(body).await.unwrap();
            }
            let mut result = Vec::new();
            reader.read_to_end(&mut result).await.unwrap();
            (ack, result)
        })
        .await
        .unwrap()
    }

    async fn send(&self, event: sodashitsu_protocol::agent_report::Event) {
        use sodashitsu_protocol::pane_invocation::{Capability, Operation, Reply, Request};
        let capability = Capability::new(*self.capability.bytes());
        let mut request = Request::status(self.target, capability);
        request.operation = Operation::AgentReport(event);
        let mut stream = tokio::net::UnixStream::connect_addr(&self.socket)
            .await
            .unwrap();
        stream.write_all(&request.encode()).await.unwrap();
        let mut response = Vec::new();
        tokio::time::timeout(WAIT, stream.take(2048).read_to_end(&mut response))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            Reply::parse(&response),
            Some(Reply::ReportAccepted(self.target))
        );
    }
}

async fn prompt_reporter(fixture: &AgentHttpFixture, pane: Uuid, run: Uuid) -> PromptReporter {
    use crate::runtime::panes::Operation as PaneOperation;
    let info = fixture
        .server
        .shared
        .panes
        .call(fixture.secret(), PaneOperation::Status(pane))
        .await
        .unwrap();
    prompt_reporter_for_pid(info["pid"].as_u64().unwrap(), pane, run).await
}

async fn prompt_reporter_for_pid(pid: u64, pane: Uuid, run: Uuid) -> PromptReporter {
    use sodashitsu_protocol::pane_invocation::{self, Capability, Target};
    use std::os::{linux::net::SocketAddrExt, unix::net::SocketAddr};

    let env = tokio::time::timeout(WAIT, async {
        loop {
            let raw = fs::read(format!("/proc/{pid}/environ")).unwrap();
            if raw
                .split(|byte| *byte == 0)
                .any(|entry| entry.starts_with(b"SODA_PANE_CAPABILITY="))
            {
                return raw;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    let environment = |name| {
        let prefix = format!("{name}=");
        env.split(|byte| *byte == 0)
            .find_map(|entry| entry.strip_prefix(prefix.as_bytes()))
            .and_then(|value| std::str::from_utf8(value).ok())
            .unwrap()
    };
    PromptReporter {
        socket: SocketAddr::from_abstract_name(environment(pane_invocation::SOCKET_ENV))
            .unwrap()
            .into(),
        target: Target {
            pane_id: pane,
            run_id: run,
        },
        capability: Capability::parse(environment(pane_invocation::CAPABILITY_ENV)).unwrap(),
    }
}

async fn prompt_fixture_call(fixture: &AgentHttpFixture, method: &str, params: Value) -> Value {
    fixture.call_operator_fixture(method, params, WAIT).await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_codex_stop_needs_an_empty_composer_and_continued_revokes_enter() {
    use sodashitsu_protocol::agent_report::{
        CodexTurnActivity, Engine, Event, SessionId, Source, TurnId,
    };
    let a = AgentHttpFixture::new().await;
    let (b, requests) = AgentHttpFixture::with_shared_origin_operator_requests().await;
    let bin = a.root.join("bin");
    let native_dir = bin.join("native");
    fs::create_dir_all(&native_dir).unwrap();
    let native = native_dir.join("codex");
    fs::copy("/usr/bin/python3", &native).unwrap();
    let driver = bin.join("test_engine.py");
    fs::write(
        &driver,
        r#"
import os, select, tty
from pathlib import Path
tty.setraw(0)
os.write(1, ("\x1b[2J\x1b[19;1HWould you like to run the following command?"
             "\x1b[20;1H› 1. Yes, proceed (y)"
             "\x1b[21;1H  2. No, and tell Codex what to do differently (esc)"
             "\x1b[22;1HPress enter to confirm or esc to cancel\x1b[20;3H").encode())
Path("codex-screen-ready").touch()
rendered = False
with open("codex-input", "ab", buffering=0) as received:
    while True:
        if not rendered and Path("show-codex-composer").exists():
            os.write(1, "\x1b[2J\x1b[22;1H› \x1b[23;1H  ? for shortcuts\x1b[22;3H".encode())
            rendered = True
        if select.select([0], [], [], .01)[0]:
            data = os.read(0, 4096)
            if not data:
                break
            received.write(data)
"#,
    )
    .unwrap();
    let engine = bin.join("codex");
    fs::write(
        &engine,
        format!(
            "#!/bin/sh\nexec '{}' '{}'\n",
            native.display(),
            driver.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&engine, fs::Permissions::from_mode(0o700)).unwrap();
    a.server
        .shared
        .operator_requests
        .set_launch_path_for_test(bin.into_os_string());
    install_operator_cli(&a);
    let caller = caller(&a);
    let (_screen, grant) = screen(&a, &caller).await;
    let (link, mut peer) = attach(&b).await;
    let pin = a
        .server
        .shared
        .machines
        .get()
        .unwrap()
        .scopes
        .open(&caller, &Epoch::new(id()).unwrap(), link.clone())
        .await
        .unwrap();
    let request = &requests[0];
    let operation = launch(&pin, b.workspace, &request["request_id"]);
    post(&a, grant.id(), &operation, StatusCode::ACCEPTED).await;
    let receipt = outcome(&a, grant.id(), &operation).await;
    assert_eq!(receipt["state"], "launched", "{receipt}");
    let pane = Uuid::parse_str(receipt["location"]["pane_id"].as_str().unwrap()).unwrap();
    let run = Uuid::parse_str(receipt["location"]["run_id"].as_str().unwrap()).unwrap();
    let cwd = a
        .config
        .state_dir
        .join("machine-work")
        .join(pin.peer().to_string())
        .join(b.workspace.to_string());
    let captured = cwd.join("codex-input");
    tokio::time::timeout(WAIT, async {
        while !captured.exists() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    let reporters = prompt_reporter(&a, pane, run).await;
    let session = SessionId::parse("codex-runtime").unwrap();
    let turn = |activity| Event::CodexTurn {
        session: session.clone(),
        turn: TurnId::parse("live-turn").unwrap(),
        activity,
    };
    reporters
        .send(Event::Start {
            engine: Engine::Codex,
            session: session.clone(),
            source: Source::Startup,
        })
        .await;
    reporters.send(turn(CodexTurnActivity::Submitted)).await;
    reporters.send(turn(CodexTurnActivity::Stopped)).await;

    let target = json!({
        "pane_id":request["pane_id"], "instance_id":request["instance_id"], "request_id":request["request_id"],
    });
    let mut create = target.clone();
    create["task_file"] = json!("codex-followup.md");
    fs::write(
        b.root.join("project/codex-followup.md"),
        "private Codex instruction",
    )
    .unwrap();
    let queued = prompt_fixture_call(&b, "task.operator_prompt", create).await;
    assert_eq!(queued["state"], "queued", "{queued}");
    let instruction = queued["instruction_id"].as_str().unwrap();
    let mut status = target;
    status["instruction_id"] = json!(instruction);

    tokio::time::sleep(Duration::from_millis(3200)).await;
    assert_eq!(
        prompt_fixture_call(&b, "task.operator_prompt_status", status.clone()).await,
        queued
    );
    assert!(fs::read(&captured).unwrap().is_empty());
    fs::write(cwd.join("show-codex-composer"), "").unwrap();
    let body =
        format!("Read .soda-prompts/{instruction}.md and carry out the additional instruction.");
    tokio::time::timeout(WAIT, async {
        loop {
            let seen = fs::read(&captured).unwrap();
            if seen.len() >= body.len() {
                assert_eq!(seen, body.as_bytes());
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    reporters.send(turn(CodexTurnActivity::Continued)).await;
    tokio::time::timeout(WAIT, async {
        loop {
            let value =
                prompt_fixture_call(&b, "task.operator_prompt_status", status.clone()).await;
            if value["state"] == "unknown" {
                assert_eq!(value["instruction_id"], instruction);
                break;
            }
            assert_eq!(value["state"], "delivering", "{value}");
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(fs::read(&captured).unwrap(), body.as_bytes());
    link.stop();
    assert!(peer.wait().await.complete);
    a.finish().await;
    b.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_machine_launch_delivers_sequential_followups_on_new_waiting_reports() {
    use crate::runtime::panes::Operation as PaneOperation;
    use sodashitsu_protocol::agent_report::{Engine, Event, InputActivity, SessionId, Source};

    let a = AgentHttpFixture::new().await;
    let (b, requests) = AgentHttpFixture::with_prompt_requests().await;
    let bin = a.root.join("bin");
    fs::create_dir(&bin).unwrap();
    let engine = bin.join("claude");
    fs::write(
        &engine,
        r#"#!/usr/bin/python3
import os, time, tty
tty.setraw(0)
open('input-ready', 'wb').close()
paste = False
first_body = None
with open('followup-input', 'ab', buffering=0) as received:
    while True:
        data = os.read(0, 4096)
        if not data:
            break
        received.write(data)
        if not paste and first_body is None:
            first_body = time.monotonic_ns()
        if data.endswith(b'\r') and not paste:
            interval = time.monotonic_ns() - first_body
            os.write(1, b'\x1b[?2004h\x1b[5n')
            status = b''
            while len(status) < 4:
                chunk = os.read(0, 4 - len(status))
                assert chunk
                status += chunk
            assert status == b'\x1b[0n'
            paste = True
            with open('paste-ready.tmp', 'w') as marker:
                marker.write(str(interval))
            os.replace('paste-ready.tmp', 'paste-ready')
"#,
    )
    .unwrap();
    fs::set_permissions(engine, fs::Permissions::from_mode(0o700)).unwrap();
    a.server
        .shared
        .operator_requests
        .set_launch_path_for_test(bin.into_os_string());
    install_operator_cli(&a);
    let caller = caller(&a);
    let (_screen, grant) = screen(&a, &caller).await;
    let (link, mut peer) = attach(&b).await;
    let pin = a
        .server
        .shared
        .machines
        .get()
        .unwrap()
        .scopes
        .open(&caller, &Epoch::new(id()).unwrap(), link.clone())
        .await
        .unwrap();
    let request = &requests[0];
    let operation = launch(&pin, b.workspace, &request["request_id"]);
    post(&a, grant.id(), &operation, StatusCode::ACCEPTED).await;
    let receipt = outcome(&a, grant.id(), &operation).await;
    assert_eq!(receipt["state"], "launched", "{receipt}");
    let pane = Uuid::parse_str(receipt["location"]["pane_id"].as_str().unwrap()).unwrap();
    let run = Uuid::parse_str(receipt["location"]["run_id"].as_str().unwrap()).unwrap();
    let cwd = a
        .config
        .state_dir
        .join("machine-work")
        .join(pin.peer().to_string())
        .join(b.workspace.to_string());
    let input = cwd.join("followup-input");
    tokio::time::timeout(WAIT, async {
        while !cwd.join("input-ready").exists() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    let reporters = prompt_reporter(&a, pane, run).await;
    let session = || SessionId::parse("live-operator-fixture").unwrap();
    reporters
        .send(Event::Start {
            engine: Engine::Claude,
            session: session(),
            source: Source::Startup,
        })
        .await;

    let mut target = json!({
        "pane_id":request["pane_id"], "instance_id":request["instance_id"], "request_id":request["request_id"],
    });
    let started = tokio::time::timeout(WAIT, async {
        loop {
            let value = prompt_fixture_call(
                &b,
                "task.operator_status",
                json!({
                    "request_id":target["request_id"],
                }),
            )
            .await;
            assert!(value.get("error").is_none(), "{value}");
            if value["state"] == "launched" {
                break value;
            }
        }
    })
    .await
    .unwrap();
    assert_eq!(started["state"], "launched");
    let body = "fixture private body\n";
    fs::write(b.root.join("project").join("followup.md"), body).unwrap();
    let mut create = target.clone();
    create["task_file"] = json!("followup.md");
    let queued = prompt_fixture_call(&b, "task.operator_prompt", create).await;
    assert_eq!(queued["state"], "queued", "{queued}");
    assert!(fs::read(&input).unwrap_or_default().is_empty());
    let observation = a.server.shared.panes.agent_context();
    let physical_reads = observation.physical_reads_for_test();
    tokio::time::sleep(Duration::from_millis(3200)).await;
    assert_eq!(
        observation.physical_reads_for_test(),
        physical_reads,
        "no official candidate"
    );
    let last_seen = a
        .server
        .shared
        .auth
        .session_last_seen_for_test(&a.secret())
        .unwrap();
    let instruction = queued["instruction_id"].as_str().unwrap();
    target["instruction_id"] = json!(instruction);
    reporters
        .send(Event::InputActivity {
            engine: Engine::Claude,
            session: session(),
            state: InputActivity::Waiting,
        })
        .await;
    let sent = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let value =
                prompt_fixture_call(&b, "task.operator_prompt_status", target.clone()).await;
            if value["state"] == "sent" {
                break value;
            }
            assert!(
                value["state"] == "queued" || value["state"] == "delivering",
                "{value}"
            );
        }
    })
    .await
    .unwrap();
    assert_eq!(sent["instruction_id"], instruction);
    assert_eq!(
        a.server.shared.auth.session_last_seen_for_test(&a.secret()),
        Some(last_seen)
    );

    let path = cwd.join(".soda-prompts").join(format!("{instruction}.md"));
    assert_eq!(fs::read_to_string(&path).unwrap(), body);
    let bytes =
        format!("Read .soda-prompts/{instruction}.md and carry out the additional instruction.\r");
    tokio::time::timeout(WAIT, async {
        loop {
            if let Ok(value) = fs::read(&input)
                && value.len() >= bytes.len()
            {
                assert_eq!(value, bytes.as_bytes());
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();

    let second_body = "different private body\n";
    fs::write(b.root.join("project").join("followup-two.md"), second_body).unwrap();
    let mut create = target.clone();
    create.as_object_mut().unwrap().remove("instruction_id");
    create["task_file"] = json!("followup-two.md");
    let second = prompt_fixture_call(&b, "task.operator_prompt", create).await;
    assert_eq!(second["state"], "queued", "{second}");
    let second_id = second["instruction_id"].as_str().unwrap();
    assert_ne!(instruction, second_id);
    let mut second_lookup = target.clone();
    second_lookup["instruction_id"] = json!(second_id);
    tokio::time::sleep(Duration::from_millis(3200)).await;
    assert_eq!(
        prompt_fixture_call(&b, "task.operator_prompt_status", second_lookup.clone()).await,
        second
    );
    assert_eq!(fs::read(&input).unwrap(), bytes.as_bytes());
    assert_eq!(
        observation.physical_reads_for_test(),
        physical_reads,
        "used candidate"
    );
    let second_path = cwd.join(".soda-prompts").join(format!("{second_id}.md"));
    assert!(!second_path.exists());
    tokio::time::timeout(WAIT, async {
        while !cwd.join("paste-ready").exists() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    let interval: u64 = fs::read_to_string(cwd.join("paste-ready"))
        .unwrap()
        .parse()
        .unwrap();
    assert!(
        Duration::from_nanos(interval) >= Duration::from_millis(900),
        "Enter arrived only {interval} ns after the body"
    );

    reporters
        .send(Event::InputActivity {
            engine: Engine::Claude,
            session: session(),
            state: InputActivity::Waiting,
        })
        .await;
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let state =
                prompt_fixture_call(&b, "task.operator_prompt_status", second_lookup.clone()).await;
            if state["state"] == "sent" {
                break;
            }
            assert!(matches!(
                state["state"].as_str(),
                Some("queued" | "delivering")
            ));
        }
    })
    .await
    .unwrap();
    assert_eq!(fs::read_to_string(&second_path).unwrap(), second_body);
    assert_eq!(fs::read_to_string(&path).unwrap(), body);
    assert_eq!(
        prompt_fixture_call(&b, "task.operator_prompt_status", target).await,
        sent
    );
    let expected = format!(
        "{bytes}\x1b[200~Read .soda-prompts/{second_id}.md and carry out the additional instruction.\x1b[201~\r"
    );
    tokio::time::timeout(WAIT, async {
        loop {
            if let Ok(value) = fs::read(&input)
                && value.len() > bytes.len()
                && value.ends_with(b"\r")
            {
                assert_eq!(value, expected.as_bytes());
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(
        a.server.shared.auth.session_last_seen_for_test(&a.secret()),
        Some(last_seen)
    );

    fs::write(
        b.root.join("project").join("followup-manual.md"),
        "must wait\n",
    )
    .unwrap();
    let mut manual_request = second_lookup.clone();
    manual_request
        .as_object_mut()
        .unwrap()
        .remove("instruction_id");
    manual_request["task_file"] = json!("followup-manual.md");
    let queued = prompt_fixture_call(&b, "task.operator_prompt", manual_request).await;
    assert_eq!(queued["state"], "queued", "{queued}");
    let manual_id = queued["instruction_id"].as_str().unwrap();
    let manual_path = cwd.join(".soda-prompts").join(format!("{manual_id}.md"));
    second_lookup["instruction_id"] = json!(manual_id);
    reporters
        .send(Event::InputActivity {
            engine: Engine::Claude,
            session: session(),
            state: InputActivity::Waiting,
        })
        .await;
    let draft = format!(
        "{expected}\x1b[200~Read .soda-prompts/{manual_id}.md and carry out the additional instruction.\x1b[201~"
    );
    tokio::time::timeout(WAIT, async {
        loop {
            let current = fs::read(&input).unwrap();
            if current.len() >= draft.len() {
                assert_eq!(current, draft.as_bytes());
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    let manual_bytes = b"manual input";
    let reply = a
        .server
        .shared
        .panes
        .call(
            a.secret(),
            PaneOperation::Input(pane, run, grant.clone(), manual_bytes.to_vec()),
        )
        .await
        .unwrap();
    assert_eq!(reply["accepted_bytes"], manual_bytes.len());
    tokio::time::timeout(WAIT, async {
        loop {
            let receipt =
                prompt_fixture_call(&b, "task.operator_prompt_status", second_lookup.clone()).await;
            if receipt["state"] == "unknown" {
                assert_eq!(receipt["instruction_id"], manual_id);
                break;
            }
            assert!(
                matches!(receipt["state"].as_str(), Some("queued" | "delivering")),
                "{receipt}"
            );
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    let after_manual = [draft.as_bytes(), manual_bytes].concat();
    tokio::time::timeout(WAIT, async {
        loop {
            let current = fs::read(&input).unwrap();
            if current.len() >= after_manual.len() {
                assert_eq!(current, after_manual);
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();

    a.server
        .shared
        .panes
        .call(a.secret(), PaneOperation::Stop(pane, run, grant))
        .await
        .unwrap();
    tokio::time::timeout(WAIT, async {
        while path.exists() || second_path.exists() || manual_path.exists() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(fs::read(input).unwrap(), after_manual);
    link.stop();
    assert!(peer.wait().await.complete);
    a.finish().await;
    b.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_operator_edit_relay_tracks_unsent_and_lost_save_replies() {
    use crate::runtime::machines::proxy::OperatorFailure;
    use sodashitsu_protocol::pane_invocation::Target as PaneTarget;
    use sodashitsu_tasks::machine_operator::project_edit;
    use sodashitsu_workspace_files::{Effect, State, Text, Version, pane_edit};

    let a = AgentHttpFixture::new().await;
    let (b, requests) = AgentHttpFixture::with_operator_requests().await;
    let file = b.root.join("project/notes.md");
    fs::write(&file, "before").unwrap();
    install_engine(&a);
    let caller = caller(&a);
    let (mut socket, grant) = screen(&a, &caller).await;
    let (link, mut owner) = attach(&b).await;
    let services = a.server.shared.machines.get().unwrap();
    let pin = services
        .scopes
        .open(&caller, &Epoch::new(id()).unwrap(), link.clone())
        .await
        .unwrap();
    let launch = launch(&pin, b.workspace, &requests[0]["request_id"]);
    post(&a, grant.id(), &launch, StatusCode::ACCEPTED).await;
    let launched = outcome(&a, grant.id(), &launch).await;
    assert_eq!(launched["state"], "launched", "{launched}");
    let target = PaneTarget {
        pane_id: launched["location"]["pane_id"]
            .as_str()
            .unwrap()
            .parse()
            .unwrap(),
        run_id: launched["location"]["run_id"]
            .as_str()
            .unwrap()
            .parse()
            .unwrap(),
    };
    let location_id = |name: &str| Id::parse(launched["location"][name].as_str().unwrap()).unwrap();
    let run = a
        .server
        .shared
        .panes
        .operator_binding_run(sodashitsu_tasks::operator::Location {
            workspace: location_id("workspace_id"),
            tab: location_id("tab_id"),
            pane: location_id("pane_id"),
            run: location_id("run_id"),
        })
        .await
        .unwrap();
    let run = Arc::new(run);
    project_history_requires_the_exact_relay_reply(&a, &caller, Arc::clone(&run)).await;
    project_commit_diff_requires_the_exact_relay_reply(&a, &caller, Arc::clone(&run)).await;
    failed_project_open_keeps_its_lease_until_physical_join(&a, &caller, run).await;
    let a_file = a
        .config
        .state_dir
        .join("machine-work")
        .join(pin.peer().to_string())
        .join(b.workspace.to_string())
        .join("notes.md");
    fs::write(&a_file, "local A").unwrap();
    let broker = &a.server.shared.operator_requests;
    let path = pane_edit::path("notes.md").unwrap();
    let read = pane_edit::Request::Read(path.clone());
    let deadline = || tokio::time::Instant::now() + WAIT;
    let (access, document_id, version) = tokio::time::timeout(WAIT, async {
        loop {
            if let Ok(access) = broker.project_access(target) {
                match access.edit(broker, &read, deadline()).await {
                    Ok(project_edit::Reply::Read {
                        document_id: Some(id),
                        version,
                        text,
                        ..
                    }) => {
                        assert_eq!(text.as_str(), "before");
                        break (access, id, version);
                    }
                    Err(
                        OperatorFailure::Before(Error::NotFound)
                        | OperatorFailure::Refused(Error::NotFound),
                    ) => {}
                    _ => panic!("expected B's editable file"),
                }
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();

    let save = pane_edit::Request::Save {
        path: path.clone(),
        document_id,
        version,
        text: Text::parse("after").unwrap(),
    };
    let status = pane_edit::Request::Status { path, document_id };

    {
        let (before, release) = services.relay.pause_next_before_send();
        let cutoff = tokio::time::Instant::now() + Duration::from_millis(650);
        let unsent = access.edit(broker, &save, cutoff);
        tokio::pin!(unsent);
        tokio::select! {
            result = &mut unsent => panic!("save completed before the test reached the send fence: {:?}", result.err()),
            reached = tokio::time::timeout(WAIT, before) => reached.unwrap().unwrap(),
        }
        tokio::time::sleep_until(cutoff).await;
        release.send(()).unwrap();
        assert!(matches!(
            unsent.await,
            Err(OperatorFailure::Before(Error::Unavailable))
        ));
    }
    assert!(matches!(
        access.edit(broker, &status, deadline()).await,
        Ok(project_edit::Reply::Status { status, .. }) if *status.state() == State::Idle
    ));
    assert_eq!(fs::read(&file).unwrap(), b"before");

    {
        let (accepted, release) = b
            .server
            .shared
            .extensions
            .tasks()
            .unwrap()
            .pause_next_edit_response();
        let lost = access.edit(
            broker,
            &save,
            tokio::time::Instant::now() + Duration::from_secs(1),
        );
        tokio::pin!(lost);
        tokio::select! {
            result = &mut lost => panic!("save completed before B accepted it: {:?}", result.err()),
            reached = tokio::time::timeout(WAIT, accepted) => reached.unwrap().unwrap(),
        }
        assert!(matches!(lost.await, Err(OperatorFailure::Unconfirmed)));
        let _ = release.send(());
    }
    let saved = tokio::time::timeout(WAIT, async {
        loop {
            let Ok(project_edit::Reply::Status { status, .. }) =
                access.edit(broker, &status, deadline()).await
            else {
                panic!("the original receipt must remain accessible from a new channel");
            };
            if status.state().terminal() {
                break status;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(*saved.state(), State::Saved);
    assert_eq!(*saved.effect(), Effect::Replaced);
    assert_eq!(saved.version().as_ref(), Some(&Version::of(b"after")));
    assert_eq!(fs::read(&file).unwrap(), b"after");
    drop(access);

    use sodashitsu_protocol::pane_invocation::{Failure, Operation, Reply};
    let normal = prompt_reporter(&a, a.pane, a.run).await;
    for operation in [
        Operation::ProjectEditRead,
        Operation::ProjectEditSave,
        Operation::ProjectEditStatus,
    ] {
        assert_eq!(
            normal.project_exchange(operation, None).await.0,
            Reply::Rejected(Failure::StalePane)
        );
    }
    let reporter = prompt_reporter(&a, target.pane_id, target.run_id).await;
    let full = "\x1b".repeat(sodashitsu_workspace_files::limits::TEXT_BYTES);
    fs::write(&file, full.as_bytes()).unwrap();
    let request = read.encode().unwrap();
    let (ack, body) = reporter
        .project_exchange(Operation::ProjectEditRead, Some(&request))
        .await;
    assert_eq!(ack, Reply::Running(target));
    let Some(pane_edit::Reply::Read {
        path,
        document_id: Some(document_id),
        version,
        text,
    }) = pane_edit::Reply::parse_for(&read, &body)
    else {
        panic!("A's authenticated pane must receive B's full editable text");
    };
    assert_eq!(text.as_str(), full);
    let (ack, invalid) = reporter
        .project_exchange(Operation::ProjectEditSave, Some(b"{}\n"))
        .await;
    assert_eq!(ack, Reply::Running(target));
    assert_eq!(
        Reply::parse(&invalid),
        Some(Reply::Rejected(Failure::InvalidRequest))
    );
    let save = pane_edit::Request::Save {
        path: path.clone(),
        document_id,
        version,
        text: Text::parse("").unwrap(),
    };
    let (ack, body) = reporter
        .project_exchange(Operation::ProjectEditSave, Some(&save.encode().unwrap()))
        .await;
    assert_eq!(ack, Reply::Running(target));
    assert!(
        matches!(pane_edit::Reply::parse_for(&save, &body), Some(pane_edit::Reply::Status(receipt)) if *receipt.state() == State::Queued)
    );
    let status = pane_edit::Request::Status { path, document_id };
    let request = status.encode().unwrap();
    let final_version = tokio::time::timeout(WAIT, async {
        loop {
            let (ack, body) = reporter
                .project_exchange(Operation::ProjectEditStatus, Some(&request))
                .await;
            assert_eq!(ack, Reply::Running(target));
            let Some(pane_edit::Reply::Status(receipt)) =
                pane_edit::Reply::parse_for(&status, &body)
            else {
                panic!("expected the edit's receipt");
            };
            if receipt.state().terminal() {
                assert_eq!(*receipt.state(), State::Saved);
                break receipt.version().clone();
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(final_version, Some(Version::of(b"")));
    assert!(fs::read(&file).unwrap().is_empty());
    assert_eq!(fs::read(a_file).unwrap(), b"local A");

    let request = read.encode().unwrap();
    let (_, body) = reporter
        .project_exchange(Operation::ProjectEditRead, Some(&request))
        .await;
    let Some(pane_edit::Reply::Read {
        path,
        document_id: Some(document_id),
        version,
        ..
    }) = pane_edit::Reply::parse_for(&read, &body)
    else {
        panic!("expected a new edit ticket for the saved file");
    };
    let write = pane_edit::Request::Save {
        path,
        document_id,
        version,
        text: Text::parse("confirmed on B").unwrap(),
    };
    let body = write.encode().unwrap();
    {
        let (prepared, release) = services.relay.pause_next_before_send();
        let waiting = reporter.project_exchange(Operation::ProjectEditSave, Some(&body));
        tokio::pin!(waiting);
        tokio::select! {
            _ = &mut waiting => panic!("the client finished before the send gate"),
            entered = tokio::time::timeout(WAIT, prepared) => entered.unwrap().unwrap(),
        }
        let (ack, result) = waiting.await;
        assert_eq!(ack, Reply::Running(target));
        assert_eq!(
            Reply::parse(&result),
            Some(Reply::Rejected(Failure::Unavailable)),
            "a pending SSH channel with no DATA must be a known refusal"
        );
        let remaining = broker.project_access(target).unwrap();
        assert!(matches!(broker.project_access(target), Err(Error::Busy)));
        assert!(fs::read(&file).unwrap().is_empty());
        release.send(()).unwrap();
        drop(remaining);
    }

    let (accepted, release) = b
        .server
        .shared
        .extensions
        .tasks()
        .unwrap()
        .pause_next_edit_response();
    {
        let waiting = reporter.project_exchange(Operation::ProjectEditSave, Some(&body));
        tokio::pin!(waiting);
        tokio::select! {
            _ = &mut waiting => panic!("the client finished before B accepted the save"),
            accepted = tokio::time::timeout(WAIT, accepted) => accepted.unwrap().unwrap(),
        }
        a.server
            .shared
            .panes
            .call(
                a.secret(),
                crate::runtime::panes::Operation::Stop(target.pane_id, target.run_id, grant),
            )
            .await
            .unwrap();
        let (ack, result) = waiting.await;
        assert_eq!(ack, Reply::Running(target));
        assert_eq!(
            Reply::parse(&result),
            Some(Reply::Rejected(Failure::OutcomeUnknown))
        );
    }
    let _ = release.send(());
    tokio::time::timeout(WAIT, async {
        while fs::read(&file).unwrap() != b"confirmed on B" {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    let (ack, body) = reporter
        .project_exchange(Operation::ProjectEditStatus, None)
        .await;
    assert_eq!(ack, Reply::Rejected(Failure::StalePane));
    assert!(body.is_empty());
    socket.close(None).await.unwrap();
    link.stop();
    assert!(owner.wait().await.complete);
    a.finish().await;
    b.finish().await;
}

async fn project_history_requires_the_exact_relay_reply(
    a: &AgentHttpFixture,
    caller: &CallerGrant,
    run: Arc<crate::runtime::panes::BindingRun>,
) {
    use crate::runtime::machines::proxy::OperatorFailure;
    use sodashitsu_machines::control::OPERATOR_REQUESTS_CAPABILITY;
    use sodashitsu_tasks::machine_operator::{Claim, project_git_history as wire};

    let service = a.server.shared.machines.get().unwrap();
    for matching in [true, false] {
        let ((link, mut owner, mut remote), _) = raw_with_capabilities(
            id(),
            vec![
                "workspace-v1".into(),
                "terminal-v1".into(),
                OPERATOR_REQUESTS_CAPABILITY.into(),
            ],
            |socket| Box::new(socket),
        );
        let epoch = Epoch::new(id()).unwrap();
        let (pin, expected_realm) = tokio::join!(
            service.scopes.open(caller, &epoch, link.clone()),
            remote.ready(60_000)
        );
        let pin = pin.unwrap();
        let request_id = || Id::parse(&id().to_string()).unwrap();
        let query = wire::Query {
            workspace_id: request_id(),
            request_id: request_id(),
            run_id: request_id(),
            read_id: request_id(),
        };
        let request = wire::Request {
            query,
            claim: Claim::new([88; 32]).unwrap(),
        };
        let expected_request = request.encode().unwrap();
        let slot = Arc::new(tokio::sync::Semaphore::new(1))
            .try_acquire_owned()
            .unwrap();
        let result = json!({"status":"history","commits":[{
            "id":"1".repeat(40), "parents":["2".repeat(40)],
            "subject":"B fixture history","decorations":"refs/heads/main",
        }],"truncated":false});
        let reply = json!({
            "workspace_id":query.workspace_id,"request_id":query.request_id,"run_id":query.run_id,
            "read_id":if matching { query.read_id } else { request_id() },
            "result":result,
        })
        .to_string();
        let exchange = service.relay.operator_project_git_history(
            &pin,
            caller,
            request,
            Arc::new(slot),
            tokio::time::Instant::now() + WAIT,
            Arc::clone(&run),
        );
        let respond = respond_to_project_request(
            &mut remote,
            expected_realm,
            wire::PATH,
            &expected_request,
            &reply,
        );
        let (response, ()) = tokio::join!(exchange, respond);
        if matching {
            assert_eq!(response.ok().unwrap().history().to_value(), result);
        } else {
            assert!(matches!(response, Err(OperatorFailure::Unconfirmed)));
        }
        link.stop();
        assert!(owner.wait().await.complete);
    }
}

async fn respond_to_project_request(
    remote: &mut Raw,
    expected_realm: Uuid,
    path: &str,
    expected_request: &str,
    reply: &str,
) {
    use crate::runtime::bridge::io;
    use sodashitsu_machines::{control::Control, wire::Kind};
    let open = remote.read().await;
    let Control::Open {
        request_id,
        realm_id,
        kind: ChannelKind::OperatorRequests,
    } = open.control().unwrap()
    else {
        panic!("expected the dedicated operator channel");
    };
    assert_eq!(realm_id, expected_realm);
    let channel = open.channel_id();
    let opened = Control::Opened { request_id };
    io::write(
        &mut remote.socket,
        &mut remote.encoder,
        opened.kind(),
        channel,
        &opened.encode().unwrap(),
    )
    .await
    .unwrap();
    let mut received = Vec::new();
    while !received.ends_with(expected_request.as_bytes()) {
        let data = remote.read().await;
        assert_eq!(data.kind(), Kind::Data);
        assert_eq!(data.channel_id(), channel);
        received.extend_from_slice(data.payload());
        assert!(received.len() <= 4096);
    }
    assert!(received.starts_with(format!("POST {} HTTP/1.1\r\n", path).as_bytes()));
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",
        reply.len(),
    );
    io::write(
        &mut remote.socket,
        &mut remote.encoder,
        Kind::Data,
        channel,
        response.as_bytes(),
    )
    .await
    .unwrap();
}

async fn project_commit_diff_requires_the_exact_relay_reply(
    a: &AgentHttpFixture,
    caller: &CallerGrant,
    run: Arc<crate::runtime::panes::BindingRun>,
) {
    use crate::runtime::machines::proxy::OperatorFailure;
    use sodashitsu_machines::control::OPERATOR_REQUESTS_CAPABILITY;
    use sodashitsu_tasks::machine_operator::{
        Claim, project_git_commit_diff as wire, project_git_status,
    };
    use sodashitsu_workspace_files::{FilePath, GitObjectId};

    let service = a.server.shared.machines.get().unwrap();
    let commit = "1".repeat(40);
    let other = "2".repeat(40);
    let selected = "src/inside.rs";
    for (commit_id, path) in [
        (commit.as_str(), selected),
        (other.as_str(), selected),
        (commit.as_str(), "other.rs"),
    ] {
        let ((link, mut owner, mut remote), _) = raw_with_capabilities(
            id(),
            vec![
                "workspace-v1".into(),
                "terminal-v1".into(),
                OPERATOR_REQUESTS_CAPABILITY.into(),
            ],
            |socket| Box::new(socket),
        );
        let epoch = Epoch::new(id()).unwrap();
        let (pin, expected_realm) = tokio::join!(
            service.scopes.open(caller, &epoch, link.clone()),
            remote.ready(60_000)
        );
        let pin = pin.unwrap();
        let request_id = || Id::parse(&id().to_string()).unwrap();
        let scope = project_git_status::Query {
            workspace_id: request_id(),
            request_id: request_id(),
            run_id: request_id(),
            read_id: request_id(),
        };
        let request = wire::Request {
            query: wire::Query {
                scope,
                commit_id: GitObjectId::parse(&commit).unwrap(),
                path: Some(FilePath::parse(selected).unwrap()),
            },
            claim: Claim::new([88; 32]).unwrap(),
        };
        let expected_request = request.encode().unwrap();
        let slot = Arc::new(tokio::sync::Semaphore::new(1))
            .try_acquire_owned()
            .unwrap();
        let result = json!({"status":"diff","patch":"+B selected change"});
        let reply = json!({
            "workspace_id":scope.workspace_id,"request_id":scope.request_id,"run_id":scope.run_id,
            "read_id":scope.read_id,"commit_id":commit_id,"path":path,"result":result,
        })
        .to_string();
        let exchange = service.relay.operator_project_git_commit_diff(
            &pin,
            caller,
            request,
            Arc::new(slot),
            tokio::time::Instant::now() + WAIT,
            Arc::clone(&run),
        );
        let respond = respond_to_project_request(
            &mut remote,
            expected_realm,
            wire::PATH,
            &expected_request,
            &reply,
        );
        let (response, ()) = tokio::join!(exchange, respond);
        if commit_id == commit && path == selected {
            assert_eq!(response.ok().unwrap().diff().to_value(), result);
        } else {
            assert!(matches!(response, Err(OperatorFailure::Unconfirmed)));
        }
        link.stop();
        assert!(owner.wait().await.complete);
    }
}

async fn failed_project_open_keeps_its_lease_until_physical_join(
    a: &AgentHttpFixture,
    caller: &CallerGrant,
    run: Arc<crate::runtime::panes::BindingRun>,
) {
    use crate::runtime::machines::proxy::OperatorFailure;
    use sodashitsu_machines::control::{Control, OPERATOR_REQUESTS_CAPABILITY};
    use sodashitsu_tasks::machine_operator::{
        Claim, project_edit, project_git_commit_diff, project_git_history, project_git_status,
        project_git_worktree_diff,
    };
    use sodashitsu_workspace_files as files;

    let service = a.server.shared.machines.get().unwrap();
    enum Request {
        Save { expires_first: bool },
        GitStatus,
        GitHistory,
        GitCommitDiff,
        GitWorktreeDiff,
    }
    for operation in [
        Request::Save {
            expires_first: true,
        },
        Request::Save {
            expires_first: false,
        },
        Request::GitStatus,
        Request::GitHistory,
        Request::GitCommitDiff,
        Request::GitWorktreeDiff,
    ] {
        let expires_first = matches!(
            operation,
            Request::Save {
                expires_first: true
            }
        );
        let times_out = matches!(
            operation,
            Request::GitHistory | Request::GitCommitDiff | Request::GitWorktreeDiff
        );
        let (entered, joining) = oneshot::channel();
        let (release, resume) = std::sync::mpsc::channel();
        let ((link, mut owner, mut remote), _) = raw_with_capabilities(
            id(),
            vec![
                "workspace-v1".into(),
                "terminal-v1".into(),
                OPERATOR_REQUESTS_CAPABILITY.into(),
            ],
            |socket| {
                Box::new(DataGate {
                    socket,
                    reached: None,
                    partial: false,
                    drop_pause: Some((entered, resume)),
                })
            },
        );
        let epoch = Epoch::new(id()).unwrap();
        let (pin, realm) = tokio::join!(
            service.scopes.open(caller, &epoch, link.clone()),
            remote.ready(60000)
        );
        let pin = pin.unwrap();
        let available = Arc::new(tokio::sync::Semaphore::new(1));
        let permit = Arc::new(available.clone().try_acquire_owned().unwrap());
        let relay = service.relay.clone();
        let caller = caller.clone();
        let run = run.clone();
        let request_id = || Id::parse(&id().to_string()).unwrap();
        let wait = if expires_first {
            Duration::from_millis(350)
        } else if times_out {
            WAIT + Duration::from_secs(2)
        } else {
            WAIT
        };
        let exchange = tokio::spawn(async move {
            let deadline = tokio::time::Instant::now() + wait;
            let claim = Claim::new([88; 32]).unwrap();
            match operation {
                Request::Save { .. } => {
                    let request = project_edit::Request {
                        scope: project_edit::Scope {
                            workspace_id: request_id(),
                            request_id: request_id(),
                            run_id: request_id(),
                        },
                        claim,
                        operation: project_edit::Operation::Save {
                            path: files::FilePath::parse("note").unwrap(),
                            document_id: files::Id::parse(&id().to_string()).unwrap(),
                            version: files::Version::of(b"before"),
                            text: files::Text::parse("draft").unwrap(),
                        },
                    };
                    relay
                        .operator_project_edit(&pin, &caller, request, permit, deadline, run)
                        .await
                        .map(|_| ())
                }
                Request::GitWorktreeDiff => {
                    let request = project_git_worktree_diff::Request {
                        query: project_git_worktree_diff::Query {
                            workspace_id: request_id(),
                            request_id: request_id(),
                            run_id: request_id(),
                            read_id: request_id(),
                            mode: files::GitDiffMode::Unstaged,
                            path: None,
                        },
                        claim,
                    };
                    relay
                        .operator_project_git_worktree_diff(
                            &pin, &caller, request, permit, deadline, run,
                        )
                        .await
                        .map(|_| ())
                }
                Request::GitCommitDiff => {
                    let request = project_git_commit_diff::Request {
                        query: project_git_commit_diff::Query {
                            scope: project_git_status::Query {
                                workspace_id: request_id(),
                                request_id: request_id(),
                                run_id: request_id(),
                                read_id: request_id(),
                            },
                            commit_id: files::GitObjectId::parse(&"1".repeat(40)).unwrap(),
                            path: None,
                        },
                        claim,
                    };
                    relay
                        .operator_project_git_commit_diff(
                            &pin, &caller, request, permit, deadline, run,
                        )
                        .await
                        .map(|_| ())
                }
                Request::GitHistory => {
                    let request = project_git_history::Request {
                        query: project_git_history::Query {
                            workspace_id: request_id(),
                            request_id: request_id(),
                            run_id: request_id(),
                            read_id: request_id(),
                        },
                        claim,
                    };
                    relay
                        .operator_project_git_history(&pin, &caller, request, permit, deadline, run)
                        .await
                        .map(|_| ())
                }
                Request::GitStatus => {
                    let request = project_git_status::Request {
                        query: project_git_status::Query {
                            workspace_id: request_id(),
                            request_id: request_id(),
                            run_id: request_id(),
                            read_id: request_id(),
                        },
                        claim,
                    };
                    relay
                        .operator_project_git_status(&pin, &caller, request, permit, deadline, run)
                        .await
                        .map(|_| ())
                }
            }
        });
        assert!(
            matches!(remote.read().await.control(), Ok(Control::Open { realm_id, kind: ChannelKind::OperatorRequests, .. }) if realm_id == realm)
        );
        if !expires_first && !times_out {
            link.stop();
        }
        let result = tokio::time::timeout(wait + Duration::from_secs(1), exchange)
            .await
            .unwrap()
            .unwrap();
        if expires_first {
            assert!(matches!(
                result,
                Err(OperatorFailure::Before(Error::Unavailable))
            ));
            link.stop();
        } else if times_out {
            assert!(matches!(
                result,
                Err(OperatorFailure::Before(Error::OutcomeUnknown))
            ));
        } else {
            assert!(matches!(
                result,
                Err(OperatorFailure::Before(
                    Error::Closed | Error::OutcomeUnknown
                ))
            ));
        }
        tokio::time::timeout(WAIT, joining).await.unwrap().unwrap();
        assert!(
            tokio::time::timeout(
                Duration::from_millis(150),
                available.clone().acquire_owned()
            )
            .await
            .is_err(),
            "an accepted OPEN still owns its project lease while the physical link is joining"
        );
        release.send(()).unwrap();
        assert!(owner.wait().await.complete);
        assert!(
            tokio::time::timeout(WAIT, available.acquire_owned())
                .await
                .unwrap()
                .is_ok()
        );
    }
}
