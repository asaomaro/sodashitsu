use super::*;
use crate::runtime::caller::CallerGrant;
use sodashitsu_protocol::pane_invocation::{Failure, Reply, Target, project_read};
use std::{
    future::Future,
    path::{Path, PathBuf},
};

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn file_publication_suppresses_complete_body_after_held_login_revocation() {
    check_file_publication(false, false, None).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn file_publication_suppresses_b_refusal_after_held_login_revocation() {
    check_file_publication(true, false, None).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn file_publication_closes_an_incomplete_line_after_held_login_revocation() {
    check_file_publication(false, true, None).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires the built sodactl executable in SODA_TEST_SODACTL_BIN"]
async fn file_publication_mcp_preserves_request_id_after_held_login_revocation() {
    let binary = PathBuf::from(std::env::var_os("SODA_TEST_SODACTL_BIN").expect("sodactl path"));
    assert!(binary.is_absolute());
    check_file_publication(false, false, Some(&binary)).await;
    check_file_publication(true, false, Some(&binary)).await;
}

async fn check_file_publication(oversized: bool, partial: bool, sodactl: Option<&Path>) {
    const PATH: &str = "publication.md";
    const B_TEXT: &str = "B-only publication fixture";
    let a = AgentHttpFixture::new().await;
    let (b, requests) = AgentHttpFixture::with_operator_requests().await;
    let body = if oversized {
        vec![b'x'; project_read::TEXT_BYTES + 1]
    } else {
        B_TEXT.as_bytes().to_vec()
    };
    fs::write(b.root.join("project").join(PATH), body).unwrap();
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
    let operation = launch(&pin, b.workspace, &requests[0]["request_id"]);
    post(&a, grant.id(), &operation, StatusCode::ACCEPTED).await;
    let launched = outcome(&a, grant.id(), &operation).await;
    assert_eq!(launched["state"], "launched");
    let location = |key: &str| Id::parse(launched["location"][key].as_str().unwrap()).unwrap();
    let target = Target {
        pane_id: location("pane_id").as_uuid(),
        run_id: location("run_id").as_uuid(),
    };
    let reporter = prompt_reporter(&a, target.pane_id, target.run_id).await;
    screen.close(None).await.unwrap();
    let request = project_read::encode_request(PATH).unwrap();
    let (ack, body) = reporter.project_request(Some(&request)).await;
    assert_eq!(ack, Reply::Running(target));
    if oversized {
        assert_eq!(
            Reply::parse(&body),
            Some(Reply::Rejected(Failure::InvalidRequest))
        );
    } else {
        assert_eq!(
            project_read::parse_reply(PATH, &body).as_deref(),
            Some(B_TEXT)
        );
    }

    if let Some(binary) = sodactl {
        let arguments = json!({"operation":"file","action":"read","path":PATH});
        let call = mcp_tool(binary, &reporter, "paused-file-read", arguments);
        let response = after_revocation(&a, &caller, false, call).await;
        assert_tool_error(&response, "ProjectReadError", "stale_pane");
    } else {
        let (ack, body) = after_revocation(
            &a,
            &caller,
            partial,
            reporter.project_request(Some(&request)),
        )
        .await;
        assert_eq!(ack, Reply::Running(target));
        if partial {
            assert_eq!(&body, b"{");
            assert!(Reply::parse(&body).is_none());
        } else {
            assert_eq!(
                Reply::parse(&body),
                Some(Reply::Rejected(Failure::StalePane))
            );
        }
        assert!(project_read::parse_reply(PATH, &body).is_none());
    }
    link.stop();
    assert!(owner.wait().await.complete);
    a.finish().await;
    b.finish().await;
}

pub(super) async fn after_revocation<T: std::fmt::Debug>(
    a: &AgentHttpFixture,
    caller: &CallerGrant,
    partial: bool,
    response: impl Future<Output = T>,
) -> T {
    during_publication(a, partial, response, async {
        auth_command(
            &a.server.shared.auth,
            Command::Logout {
                session_id: caller.session(),
            },
        )
        .await
        .unwrap();
    })
    .await
}

pub(super) async fn during_publication<T: std::fmt::Debug>(
    a: &AgentHttpFixture,
    partial: bool,
    response: impl Future<Output = T>,
    revoke: impl Future<Output = ()>,
) -> T {
    let (entered, release) = a
        .server
        .shared
        .operator_requests
        .pause_next_project_pane_publication(partial);
    tokio::pin!(response);
    tokio::select! {
        result = &mut response => panic!("project response reached the pane before revocation: {result:?}"),
        pause = tokio::time::timeout(WAIT, entered) => pause.unwrap().unwrap(),
    }
    revoke.await;
    let _ = release.send(());
    response.await
}

pub(super) fn assert_tool_error(response: &Value, name: &str, message: &str) {
    assert_eq!(response["result"]["isError"], true);
    let content = response["result"]["content"].as_array().unwrap();
    assert_eq!(content.len(), 1);
    assert_eq!(content[0]["type"], "text");
    let error: Value = serde_json::from_str(content[0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(error, json!({"error": {"name":name,"message":message}}));
}

pub(super) fn pane_command(binary: &Path, reporter: &PromptReporter) -> tokio::process::Command {
    use sodashitsu_protocol::pane_invocation::{CAPABILITY_ENV, PANE_ENV, RUN_ENV, SOCKET_ENV};

    let mut command = tokio::process::Command::new(binary);
    command
        .env_clear()
        .env(PANE_ENV, reporter.target.pane_id.to_string())
        .env(RUN_ENV, reporter.target.run_id.to_string())
        .env(CAPABILITY_ENV, reporter.capability.encode())
        .env(
            SOCKET_ENV,
            std::str::from_utf8(reporter.socket.as_abstract_name().unwrap()).unwrap(),
        )
        .kill_on_drop(true);
    command
}

pub(super) async fn mcp_tool(
    binary: &Path,
    reporter: &PromptReporter,
    id: &str,
    arguments: Value,
) -> Value {
    use std::process::Stdio;
    use tokio::io::AsyncWriteExt;

    let mut child = pane_command(binary, reporter)
        .args(["work", "mcp"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let mut stdin = child.stdin.take().unwrap();
        for frame in [
            json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
                "protocolVersion":"2025-11-25","capabilities":{},
                "clientInfo":{"name":"publication-fixture","version":"1"}}}),
            json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
            json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{
                "name":"remote_work","arguments":arguments}}),
        ] {
            stdin
                .write_all(format!("{frame}\n").as_bytes())
                .await
                .unwrap();
        }
    }
    let output = tokio::time::timeout(Duration::from_secs(10), child.wait_with_output())
        .await
        .unwrap()
        .unwrap();
    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    let replies = String::from_utf8(output.stdout).unwrap();
    let mut replies = replies
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap());
    assert_eq!(replies.next().unwrap()["id"], 1);
    let result = replies.next().unwrap();
    assert_eq!(result["id"], id);
    assert!(replies.next().is_none());
    result
}
