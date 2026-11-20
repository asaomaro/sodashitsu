use super::{
    operator_file_publication::{assert_tool_error, during_publication, mcp_tool},
    *,
};
use sodashitsu_protocol::{
    pane_invocation::{Failure, Reply, Target},
    work_memory::{Action, ContentVersion, Name, Reply as MemoReply, Text},
};
use sodashitsu_tasks::machine_operator::project_memory as wire;
use sodashitsu_workspace_files::Version;
use std::{os::unix::fs::MetadataExt, path::PathBuf};

const NOTE: &str = "work.md";
const OLD: &str = "B-only initial memo";
const NEW: &str = "B-only committed memo";

enum Boundary {
    BeforeSend,
    EpochAfterDataCheck,
    LostReply,
    Revoked {
        write: bool,
        partial: bool,
    },
    McpBeforeSend(PathBuf),
    McpLostReply(PathBuf),
    McpRevoked {
        binary: PathBuf,
        write: bool,
        partial: bool,
    },
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn memory_publication_preserves_an_unsent_write_refusal() {
    check_memory(Boundary::BeforeSend).await;
}

// Keep the cancellation worker from running between the ordinary scope check
// and its synchronous physical poll. The test actually invalidates the A scope.
#[tokio::test]
async fn memory_publication_fences_the_physical_send_after_scope_revocation() {
    check_memory(Boundary::EpochAfterDataCheck).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn memory_publication_reads_one_committed_write_after_losing_the_reply() {
    check_memory(Boundary::LostReply).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn memory_publication_stops_reads_and_writes_at_each_logout_boundary() {
    for (write, partial) in [(false, false), (false, true), (true, false), (true, true)] {
        check_memory(Boundary::Revoked { write, partial }).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires the built sodactl executable in SODA_TEST_SODACTL_BIN"]
async fn memory_publication_mcp_keeps_rpc_ids_when_a_write_is_unsent_or_loses_a_reply() {
    let binary = PathBuf::from(std::env::var_os("SODA_TEST_SODACTL_BIN").expect("sodactl path"));
    assert!(binary.is_absolute());
    check_memory(Boundary::McpBeforeSend(binary.clone())).await;
    check_memory(Boundary::McpLostReply(binary.clone())).await;
    for (write, partial) in [(false, false), (false, true), (true, false), (true, true)] {
        check_memory(Boundary::McpRevoked {
            binary: binary.clone(),
            write,
            partial,
        })
        .await;
    }
}

fn note() -> Name {
    Name::new(NOTE.to_owned()).unwrap()
}

fn write(text: &str, expected_version: Option<ContentVersion>) -> Action {
    Action::Write {
        name: note(),
        text: Text::new(text.to_owned()).unwrap(),
        expected_version,
    }
}

async fn exchange(reporter: &PromptReporter, action: &Action) -> (Reply, Vec<u8>) {
    reporter
        .project_exchange(
            wire::Kind::for_action(action).pane_operation(),
            Some(&wire::pane::encode_request(action).unwrap()),
        )
        .await
}

async fn check_memory(boundary: Boundary) {
    let a = AgentHttpFixture::new().await;
    let (b, requests) = AgentHttpFixture::with_operator_requests().await;
    let file = b
        .root
        .join("project/.soda/agent-memory")
        .join(requests[0]["pane_id"].as_str().unwrap())
        .join(NOTE);
    install_engine(&a);
    let caller = caller(&a);
    let (mut screen, grant) = screen(&a, &caller).await;
    let (link, mut owner) = attach(&b).await;
    let services = a.server.shared.machines.get().unwrap();
    let epoch = Epoch::new(id()).unwrap();
    let pin = services
        .scopes
        .open(&caller, &epoch, link.clone())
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
    if matches!(boundary, Boundary::LostReply) {
        let id = |key| Id::parse(launched["location"][key].as_str().unwrap()).unwrap();
        let run = a
            .server
            .shared
            .panes
            .operator_binding_run(sodashitsu_tasks::operator::Location {
                workspace: id("workspace_id"),
                tab: id("tab_id"),
                pane: id("pane_id"),
                run: id("run_id"),
            })
            .await
            .unwrap();
        memory_relay_requires_the_operation_and_content_version(&a, &caller, Arc::new(run)).await;
    }
    let reporter = prompt_reporter(&a, target.pane_id, target.run_id).await;
    screen.close(None).await.unwrap();

    let create = write(OLD, None);
    let (ack, raw) = exchange(&reporter, &create).await;
    assert_eq!(ack, Reply::Running(target));
    let Ok(Ok(MemoReply::Written {
        content_version, ..
    })) = wire::pane::parse_reply(&create, &raw)
    else {
        panic!("B must create the actual memo through the Unix socket");
    };
    assert_eq!(fs::read(&file).unwrap(), OLD.as_bytes());
    let creation_inode = fs::metadata(&file).unwrap().ino();
    let (ack, raw) = exchange(&reporter, &create).await;
    assert_eq!(ack, Reply::Running(target));
    assert!(matches!(
        wire::pane::parse_reply(&create, &raw),
        Ok(Err(wire::Failure::Conflict))
    ));
    assert_eq!(fs::metadata(&file).unwrap().ino(), creation_inode);
    let mcp_write = json!({
        "operation": "memory", "action": "write", "name": NOTE,
        "content": NEW, "version": content_version.as_str(),
    });
    let mcp_read = json!({"operation":"memory","action":"read","name":NOTE});
    let update = write(NEW, Some(content_version));
    let read = Action::Read { name: note() };
    let logout = || async {
        auth_command(
            &a.server.shared.auth,
            Command::Logout {
                session_id: caller.session(),
            },
        )
        .await
        .unwrap();
    };
    match boundary {
        Boundary::BeforeSend => {
            let (entered, resume) = services.relay.pause_next_before_send();
            let pending = exchange(&reporter, &update);
            tokio::pin!(pending);
            tokio::select! {
                result = &mut pending => panic!("memo completed before it was sent: {result:?}"),
                ready = tokio::time::timeout(WAIT, entered) => ready.unwrap().unwrap(),
            }
            logout().await;
            let (ack, raw) = pending.await;
            let _ = resume.send(());
            assert_eq!(ack, Reply::Running(target));
            assert_eq!(
                Reply::parse(&raw),
                Some(Reply::Rejected(Failure::Unauthorized))
            );
            assert_eq!(fs::read(&file).unwrap(), OLD.as_bytes());
            assert_eq!(fs::metadata(&file).unwrap().ino(), creation_inode);
        }
        Boundary::EpochAfterDataCheck => {
            let revoke = epoch.clone();
            services
                .relay
                .after_next_data_check(move || revoke.invalidate());
            let (ack, raw) = exchange(&reporter, &update).await;
            assert_eq!(ack, Reply::Running(target));
            let reason = Reply::parse(&raw);
            assert!(
                matches!(
                    reason,
                    Some(Reply::Rejected(Failure::StalePane | Failure::Unavailable))
                ),
                "an invalidated scope must prevent the first physical byte: {reason:?}"
            );
            assert!(epoch.check().is_err());
            assert_eq!(fs::read(&file).unwrap(), OLD.as_bytes());
            assert_eq!(fs::metadata(&file).unwrap().ino(), creation_inode);
        }
        Boundary::LostReply => {
            let tasks = b.server.shared.extensions.tasks().unwrap();
            let (entered, resume) = tasks.pause_next_memory_reply_after_encoding();
            let pending = exchange(&reporter, &update);
            tokio::pin!(pending);
            tokio::select! {
                result = &mut pending => panic!("memo returned before B committed: {result:?}"),
                ready = tokio::time::timeout(WAIT, entered) => ready.unwrap().unwrap(),
            }
            assert_eq!(fs::read(&file).unwrap(), NEW.as_bytes());
            let replaced = fs::metadata(&file).unwrap().ino();
            assert_ne!(replaced, creation_inode);
            let (mut replay, release_replay) = tasks.pause_next_memory_reply_after_encoding();
            let (ack, raw) = pending.await;
            assert_eq!(ack, Reply::Running(target));
            assert_eq!(
                Reply::parse(&raw),
                Some(Reply::Rejected(Failure::OutcomeUnknown))
            );
            assert!(matches!(
                replay.try_recv(),
                Err(tokio::sync::oneshot::error::TryRecvError::Empty)
            ));
            drop(release_replay);
            let _ = resume.send(());
            assert!(pin.check_held(&caller).is_ok());
            let (ack, raw) = exchange(&reporter, &read).await;
            assert_eq!(ack, Reply::Running(target));
            assert!(matches!(
                wire::pane::parse_reply(&read, &raw),
                Ok(Ok(MemoReply::Read { text, content_version, .. }))
                    if text.as_str() == NEW
                    && content_version.as_str() == Version::of(NEW.as_bytes()).as_str()
            ));
            assert_eq!(fs::metadata(&file).unwrap().ino(), replaced);
        }
        Boundary::McpBeforeSend(binary) => {
            let (entered, resume) = services.relay.pause_next_before_send();
            let pending = mcp_tool(&binary, &reporter, "memo-before-send", mcp_write);
            tokio::pin!(pending);
            tokio::select! {
                result = &mut pending => panic!("memo returned before it was sent: {result:?}"),
                ready = tokio::time::timeout(WAIT, entered) => ready.unwrap().unwrap(),
            }
            logout().await;
            let result = pending.await;
            let _ = resume.send(());
            assert_tool_error(&result, "ProjectMemoryError", "unauthorized");
            assert_eq!(fs::read(&file).unwrap(), OLD.as_bytes());
            assert_eq!(fs::metadata(&file).unwrap().ino(), creation_inode);
        }
        Boundary::McpLostReply(binary) => {
            let tasks = b.server.shared.extensions.tasks().unwrap();
            let (entered, resume) = tasks.pause_next_memory_reply_after_encoding();
            let pending = mcp_tool(&binary, &reporter, "memo-lost-reply", mcp_write);
            tokio::pin!(pending);
            tokio::select! {
                result = &mut pending => panic!("memo returned before B committed: {result:?}"),
                ready = tokio::time::timeout(WAIT, entered) => ready.unwrap().unwrap(),
            }
            assert_eq!(fs::read(&file).unwrap(), NEW.as_bytes());
            let inode = fs::metadata(&file).unwrap().ino();
            let result = pending.await;
            let _ = resume.send(());
            assert_tool_error(&result, "ProjectMemoryError", "outcome_unknown");
            assert!(pin.check_held(&caller).is_ok());
            let readback = mcp_tool(&binary, &reporter, "memo-lost-readback", mcp_read).await;
            assert_eq!(readback["result"]["isError"], false);
            let decoded: Value =
                serde_json::from_str(readback["result"]["content"][0]["text"].as_str().unwrap())
                    .unwrap();
            assert_eq!(
                decoded,
                json!({
                    "name":NOTE, "text":NEW, "content_version":Version::of(NEW.as_bytes()).as_str(),
                })
            );
            assert_eq!(fs::metadata(&file).unwrap().ino(), inode);
        }
        Boundary::McpRevoked {
            binary,
            write,
            partial,
        } => {
            let action = if write { mcp_write } else { mcp_read };
            let result = during_publication(
                &a,
                partial,
                mcp_tool(&binary, &reporter, "memo-revoked", action),
                async {
                    if write {
                        assert_eq!(fs::read(&file).unwrap(), NEW.as_bytes());
                    }
                    logout().await;
                },
            )
            .await;
            let reason = if write {
                "outcome_unknown"
            } else if partial {
                "project memory reply is invalid"
            } else {
                "stale_pane"
            };
            assert_tool_error(&result, "ProjectMemoryError", reason);
        }
        Boundary::Revoked { write, partial } => {
            let action = if write { &update } else { &read };
            let (ack, raw) = during_publication(&a, partial, exchange(&reporter, action), async {
                if write {
                    assert_eq!(fs::read(&file).unwrap(), NEW.as_bytes());
                }
                logout().await;
            })
            .await;
            assert_eq!(ack, Reply::Running(target));
            if partial {
                assert_eq!(raw, b"{", "the next byte or frame must be withheld");
            } else {
                let reason = if write {
                    Failure::OutcomeUnknown
                } else {
                    Failure::StalePane
                };
                assert_eq!(Reply::parse(&raw), Some(Reply::Rejected(reason)));
            }
            assert!(wire::pane::parse_reply(action, &raw).is_err());
        }
    }

    link.stop();
    assert!(owner.wait().await.complete);
    a.finish().await;
    b.finish().await;
}

async fn memory_relay_requires_the_operation_and_content_version(
    a: &AgentHttpFixture,
    caller: &CallerGrant,
    run: Arc<crate::runtime::panes::BindingRun>,
) {
    use crate::runtime::machines::proxy::OperatorFailure;
    use sodashitsu_machines::control::OPERATOR_REQUESTS_CAPABILITY;
    use sodashitsu_tasks::machine_operator::{Claim, project_edit::Scope};

    let service = a.server.shared.machines.get().unwrap();
    let identifier = || Id::parse(&id().to_string()).unwrap();
    let for_text = |value: &str| {
        ContentVersion::new(Version::of(value.as_bytes()).as_str().to_owned()).unwrap()
    };
    for mismatch in ["operation_id", "content_version", ""] {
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
        let (pin, realm) = tokio::join!(
            service.scopes.open(caller, &epoch, link.clone()),
            remote.ready(60_000)
        );
        let pin = pin.unwrap();
        let request = wire::Request {
            scope: Scope {
                workspace_id: identifier(),
                request_id: identifier(),
                run_id: identifier(),
            },
            operation_id: identifier(),
            claim: Claim::new([23; 32]).unwrap(),
            action: Arc::new(write(NEW, Some(for_text(OLD)))),
        };
        let payload = request.encode().unwrap();
        let valid = wire::encode_reply(
            &request,
            &Ok(MemoReply::Written {
                name: note(),
                content_version: for_text(NEW),
            }),
        )
        .unwrap();
        let mut response: Value = serde_json::from_str(&valid).unwrap();
        match mismatch {
            "operation_id" => response["operation_id"] = json!(identifier()),
            "content_version" => {
                response["result"]["ok"]["content_version"] = json!(for_text(OLD).as_str())
            }
            _ => {}
        }
        let slot = Arc::new(tokio::sync::Semaphore::new(1))
            .try_acquire_owned()
            .unwrap();
        let exchange = service.relay.operator_project_memory(
            &pin,
            caller,
            request,
            Arc::new(slot),
            tokio::time::Instant::now() + WAIT,
            run.clone(),
        );
        let body = response.to_string();
        let peer = respond_to_project_request(
            &mut remote,
            realm,
            wire::Kind::Write.path(),
            &payload,
            &body,
        );
        let (received, ()) = tokio::join!(exchange, peer);
        if mismatch.is_empty() {
            assert!(
                matches!(received, Ok(Ok(MemoReply::Written { content_version, .. })) if content_version == for_text(NEW))
            );
        } else {
            assert!(
                matches!(received, Err(OperatorFailure::Unconfirmed)),
                "{mismatch}"
            );
        }
        link.stop();
        assert!(owner.wait().await.complete);
    }
}
