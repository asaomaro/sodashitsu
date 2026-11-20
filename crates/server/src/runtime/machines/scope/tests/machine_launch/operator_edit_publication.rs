use super::{
    operator_file_publication::{assert_tool_error, during_publication, mcp_tool, pane_command},
    *,
};
use sodashitsu_protocol::pane_invocation::{Failure, Operation, Reply, Target};
use sodashitsu_workspace_files::{Text, pane_edit};
use std::{os::unix::fs::MetadataExt, path::PathBuf};

const FILE: &str = "task.md";
const ORIGINAL: &str = "B-only editable text";
const UPDATED: &str = "B-only committed change";

#[derive(Clone, Copy)]
enum Boundary {
    BeforeSend,
    BeforeReply(Revocation),
    PartialReply(Revocation),
    LostReply,
    SharedWriter,
}

#[derive(Clone, Copy)]
enum Revocation {
    Login,
    Link,
    Run,
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn edit_publication_retains_known_unsent_save_after_held_login_revocation() {
    check_edit_publication(Operation::ProjectEditSave, Boundary::BeforeSend, None).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn edit_publication_suppresses_read_after_held_login_revocation() {
    check_edit_publication(
        Operation::ProjectEditRead,
        Boundary::BeforeReply(Revocation::Login),
        None,
    )
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn edit_publication_suppresses_status_after_held_login_revocation() {
    check_edit_publication(
        Operation::ProjectEditStatus,
        Boundary::BeforeReply(Revocation::Login),
        None,
    )
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn edit_publication_reports_unknown_save_after_held_login_revocation() {
    check_edit_publication(
        Operation::ProjectEditSave,
        Boundary::BeforeReply(Revocation::Login),
        None,
    )
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn edit_publication_closes_partial_save_after_held_login_revocation() {
    check_edit_publication(
        Operation::ProjectEditSave,
        Boundary::PartialReply(Revocation::Login),
        None,
    )
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires the built sodactl executable in SODA_TEST_SODACTL_BIN"]
async fn edit_publication_mcp_preserves_rpc_id_after_held_login_revocation() {
    let binary = cli_binary();
    for (operation, boundary) in [
        (
            Operation::ProjectEditRead,
            Boundary::BeforeReply(Revocation::Login),
        ),
        (
            Operation::ProjectEditStatus,
            Boundary::BeforeReply(Revocation::Login),
        ),
        (
            Operation::ProjectEditRead,
            Boundary::PartialReply(Revocation::Login),
        ),
        (
            Operation::ProjectEditSave,
            Boundary::BeforeReply(Revocation::Login),
        ),
        (
            Operation::ProjectEditSave,
            Boundary::PartialReply(Revocation::Login),
        ),
    ] {
        check_edit_publication(operation, boundary, Some(&binary)).await;
    }
    for cause in [Revocation::Link, Revocation::Run] {
        for boundary in [Boundary::BeforeReply(cause), Boundary::PartialReply(cause)] {
            for operation in [Operation::ProjectEditRead, Operation::ProjectEditSave] {
                check_edit_publication(operation, boundary, Some(&binary)).await;
            }
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires the built sodactl executable in SODA_TEST_SODACTL_BIN"]
async fn edit_publication_mcp_handles_lost_save_and_competing_cli_writer() {
    let binary = cli_binary();
    for boundary in [Boundary::LostReply, Boundary::SharedWriter] {
        check_edit_publication(Operation::ProjectEditSave, boundary, Some(&binary)).await;
    }
}

fn cli_binary() -> PathBuf {
    let binary = PathBuf::from(std::env::var_os("SODA_TEST_SODACTL_BIN").expect("sodactl path"));
    assert!(binary.is_absolute());
    binary
}

async fn check_edit_publication(operation: Operation, boundary: Boundary, sodactl: Option<&Path>) {
    let a = AgentHttpFixture::new().await;
    let (b, requests) = AgentHttpFixture::with_operator_requests().await;
    let file = b.root.join("project").join(FILE);
    fs::write(&file, ORIGINAL).unwrap();
    install_engine(&a);
    let caller = caller(&a);
    let (mut screen, grant) = screen(&a, &caller).await;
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
    assert_eq!(launched["state"], "launched");
    let location = |key| Uuid::parse_str(launched["location"][key].as_str().unwrap()).unwrap();
    let target = Target {
        pane_id: location("pane_id"),
        run_id: location("run_id"),
    };
    let reporter = prompt_reporter(&a, target.pane_id, target.run_id).await;
    let stopping_run = matches!(
        boundary,
        Boundary::BeforeReply(Revocation::Run) | Boundary::PartialReply(Revocation::Run)
    );
    if !stopping_run {
        screen.close(None).await.unwrap();
    }
    let path = pane_edit::path(FILE).unwrap();
    let read = pane_edit::Request::Read(path.clone());
    let (ack, body) = reporter
        .project_exchange(Operation::ProjectEditRead, Some(&read.encode().unwrap()))
        .await;
    assert_eq!(ack, Reply::Running(target));
    let Some(pane_edit::Reply::Read {
        document_id: Some(document_id),
        version,
        text,
        ..
    }) = pane_edit::Reply::parse_for(&read, &body)
    else {
        panic!("authorized pane did not receive the editable B file");
    };
    assert_eq!(text.as_str(), ORIGINAL);
    let save_mcp = json!({
        "operation":"edit","action":"save","path":path,"document_id":document_id,
        "version":version,"text":UPDATED,
    });
    if matches!(boundary, Boundary::LostReply | Boundary::SharedWriter) {
        let binary = sodactl.expect("real sodactl");
        match boundary {
            Boundary::LostReply => check_lost_save(&b, binary, &reporter, &file, save_mcp).await,
            Boundary::SharedWriter => {
                check_shared_writer(&b, binary, &reporter, &file, save_mcp).await
            }
            _ => unreachable!(),
        }
        link.stop();
        assert!(owner.wait().await.complete);
        a.finish().await;
        b.finish().await;
        return;
    }
    let status = pane_edit::Request::Status {
        path: path.clone(),
        document_id,
    };
    let save = pane_edit::Request::Save {
        path,
        document_id,
        version,
        text: Text::parse(UPDATED).unwrap(),
    };
    let saving = matches!(operation, Operation::ProjectEditSave);
    let query = match operation {
        Operation::ProjectEditRead => &read,
        Operation::ProjectEditStatus => &status,
        Operation::ProjectEditSave => &save,
        _ => unreachable!("edit publication operation"),
    };
    let body = query.encode().unwrap();
    if matches!(boundary, Boundary::BeforeSend) {
        let (entered, release) = services.relay.pause_next_before_send();
        let pending = reporter.project_exchange(operation, Some(&body));
        tokio::pin!(pending);
        tokio::select! {
            result = &mut pending => panic!("save completed before the physical send fence: {result:?}"),
            reached = tokio::time::timeout(WAIT, entered) => reached.unwrap().unwrap(),
        }
        auth_command(
            &a.server.shared.auth,
            Command::Logout {
                session_id: caller.session(),
            },
        )
        .await
        .unwrap();
        let (ack, response) = pending.await;
        let _ = release.send(());
        assert_eq!(ack, Reply::Running(target));
        assert_eq!(
            Reply::parse(&response),
            Some(Reply::Rejected(Failure::Unauthorized))
        );
        assert_eq!(fs::read_to_string(&file).unwrap(), ORIGINAL);
        link.stop();
        assert!(owner.wait().await.complete);
        a.finish().await;
        b.finish().await;
        return;
    }
    let (cause, partial) = match boundary {
        Boundary::BeforeReply(cause) => (cause, false),
        Boundary::PartialReply(cause) => (cause, true),
        _ => unreachable!("publication boundary"),
    };
    let revoke = async {
        if saving {
            wait_for_contents(&file, UPDATED).await;
        }
        match cause {
            Revocation::Login => {
                auth_command(
                    &a.server.shared.auth,
                    Command::Logout {
                        session_id: caller.session(),
                    },
                )
                .await
                .unwrap();
            }
            Revocation::Link => {
                link.stop();
                assert!(
                    tokio::time::timeout(WAIT, pin.physical_drained())
                        .await
                        .unwrap()
                );
                assert!(pin.check_held(&caller).is_err());
            }
            Revocation::Run => {
                a.server
                    .shared
                    .panes
                    .call(
                        a.secret(),
                        crate::runtime::panes::Operation::Stop(
                            target.pane_id,
                            target.run_id,
                            grant,
                        ),
                    )
                    .await
                    .unwrap();
            }
        }
    };
    if let Some(binary) = sodactl {
        let arguments = match operation {
            Operation::ProjectEditRead => read_arguments(FILE),
            Operation::ProjectEditStatus => status_arguments(&save_mcp),
            Operation::ProjectEditSave => save_mcp,
            _ => unreachable!("edit publication operation"),
        };
        let call = mcp_tool(binary, &reporter, "paused-edit-result", arguments);
        let reply = during_publication(&a, partial, call, revoke).await;
        let expected = match (saving, partial) {
            (true, _) => "outcome_unknown",
            (false, true) => "project file reply is invalid",
            (false, false) => "stale_pane",
        };
        assert_tool_error(&reply, "ProjectEditError", expected);
    } else {
        let (ack, response) = during_publication(
            &a,
            partial,
            reporter.project_exchange(operation, Some(&body)),
            revoke,
        )
        .await;
        assert_eq!(ack, Reply::Running(target));
        if partial {
            assert_eq!(response, b"{");
        } else {
            let reason = if saving {
                Failure::OutcomeUnknown
            } else {
                Failure::StalePane
            };
            assert_eq!(Reply::parse(&response), Some(Reply::Rejected(reason)));
        }
        assert!(pane_edit::Reply::parse_for(query, &response).is_none());
    }
    wait_for_contents(&file, if saving { UPDATED } else { ORIGINAL }).await;
    let (ack, response) = reporter
        .project_exchange(Operation::ProjectEditStatus, None)
        .await;
    assert_eq!(ack, Reply::Rejected(Failure::StalePane));
    assert!(response.is_empty());
    if stopping_run {
        screen.close(None).await.unwrap();
    }

    link.stop();
    assert!(owner.wait().await.complete);
    a.finish().await;
    b.finish().await;
}

fn read_arguments(path: &str) -> Value {
    json!({"operation":"edit","action":"read","path":path})
}

fn status_arguments(save: &Value) -> Value {
    json!({"operation":"edit","action":"status","path":save["path"],"document_id":save["document_id"]})
}

fn tool_result(response: &Value) -> Value {
    assert_eq!(response["result"]["isError"], false, "{response}");
    let content = response["result"]["content"].as_array().unwrap();
    assert_eq!(content.len(), 1);
    assert_eq!(content[0]["type"], "text");
    serde_json::from_str(content[0]["text"].as_str().unwrap()).unwrap()
}

async fn wait_for_contents(file: &Path, expected: &str) {
    tokio::time::timeout(WAIT, async {
        while fs::read_to_string(file).unwrap() != expected {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
}
async fn check_lost_save(
    b: &AgentHttpFixture,
    binary: &Path,
    reporter: &PromptReporter,
    file: &Path,
    save: Value,
) {
    let tasks = b.server.shared.extensions.tasks().unwrap();
    let (accepted, release) = tasks.pause_next_edit_response();
    let pending = mcp_tool(binary, reporter, "lost-edit-receipt", save.clone());
    tokio::pin!(pending);
    tokio::select! {
        result = &mut pending => panic!("save completed before B accepted it: {result:?}"),
        reached = tokio::time::timeout(WAIT, accepted) => reached.unwrap().unwrap(),
    }
    wait_for_contents(file, UPDATED).await;
    let committed = fs::metadata(file).unwrap();
    // The same submitted ticket would also reach this server-side response hook.
    let (mut repeated, no_replay) = tasks.pause_next_edit_response();
    let reply = pending.await;
    assert_tool_error(&reply, "ProjectEditError", "outcome_unknown");
    let _ = release.send(());
    let result = mcp_tool(
        binary,
        reporter,
        "same-edit-ticket",
        status_arguments(&save),
    )
    .await;
    let status = tool_result(&result);
    assert_eq!(status["state"], "saved");
    assert_eq!(status["effect"], "replaced");
    assert_eq!(status["path"], save["path"]);
    assert_eq!(status["document_id"], save["document_id"]);
    assert_eq!(
        status["version"],
        json!(sodashitsu_workspace_files::Version::of(UPDATED.as_bytes()))
    );
    assert!(matches!(
        repeated.try_recv(),
        Err(tokio::sync::oneshot::error::TryRecvError::Empty)
    ));
    drop(no_replay);
    assert_eq!(fs::metadata(file).unwrap().ino(), committed.ino());
}

async fn check_shared_writer(
    b: &AgentHttpFixture,
    binary: &Path,
    reporter: &PromptReporter,
    file: &Path,
    save: Value,
) {
    let competing = mcp_tool(binary, reporter, "second-edit-ticket", read_arguments(FILE)).await;
    let competing = tool_result(&competing);
    assert_ne!(save["document_id"], competing["document_id"]);
    let mut second = save.clone();
    second["document_id"] = competing["document_id"].clone();
    second["text"] = json!("second draft must not acquire the writer");

    let (writing, release) = b
        .server
        .shared
        .extensions
        .tasks()
        .unwrap()
        .pause_next_edit_permission(sodashitsu_workspace_files::State::Writing);
    let first = cli_save(binary, reporter, &save);
    tokio::pin!(first);
    let writing = tokio::time::timeout(WAIT, writing);
    tokio::pin!(writing);
    let cli_returned = tokio::select! {
        reached = &mut writing => {
            reached.unwrap().unwrap();
            false
        }
        receipt = &mut first => {
            assert_eq!(receipt["state"], "queued");
            writing.await.unwrap().unwrap();
            true
        }
    };
    assert_eq!(fs::read_to_string(file).unwrap(), ORIGINAL);
    let reply = mcp_tool(binary, reporter, "competing-edit", second.clone()).await;
    assert_tool_error(&reply, "ProjectEditError", "busy");
    assert_eq!(fs::read_to_string(file).unwrap(), ORIGINAL);
    release.send(()).unwrap();
    if !cli_returned {
        assert_eq!(first.await["state"], "queued");
    }
    wait_for_contents(file, UPDATED).await;
    let result = mcp_tool(
        binary,
        reporter,
        "unused-edit-ticket",
        status_arguments(&second),
    )
    .await;
    assert_eq!(tool_result(&result)["state"], "idle");

    let managed = ".soda/protected.txt";
    let managed_file = file.with_file_name(managed);
    fs::create_dir_all(managed_file.parent().unwrap()).unwrap();
    fs::write(&managed_file, "B's managed file").unwrap();
    let result = mcp_tool(binary, reporter, "read-managed", read_arguments(managed)).await;
    let observed = tool_result(&result);
    assert_eq!(observed["text"], "B's managed file");
    assert!(observed["document_id"].is_null());
    second["path"] = json!(managed);
    second["version"] = observed["version"].clone();
    let reply = mcp_tool(binary, reporter, "forbidden-edit", second).await;
    assert_tool_error(&reply, "ProjectEditError", "invalid_request");
    assert_eq!(
        fs::read_to_string(managed_file).unwrap(),
        "B's managed file"
    );
}

async fn cli_save(binary: &Path, reporter: &PromptReporter, save: &Value) -> Value {
    use std::process::Stdio;
    use tokio::io::AsyncWriteExt;
    let mut child = pane_command(binary, reporter)
        .args([
            "work",
            "file",
            "write",
            "--path",
            save["path"].as_str().unwrap(),
            "--document-id",
            save["document_id"].as_str().unwrap(),
            "--version",
            save["version"].as_str().unwrap(),
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(save["text"].as_str().unwrap().as_bytes())
        .await
        .unwrap();
    let out = tokio::time::timeout(WAIT, child.wait_with_output())
        .await
        .unwrap()
        .unwrap();
    assert!(
        out.status.success(),
        "{:?}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.stderr.is_empty());
    serde_json::from_slice(&out.stdout).unwrap()
}
