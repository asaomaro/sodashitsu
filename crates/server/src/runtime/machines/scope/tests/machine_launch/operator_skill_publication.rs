use super::{
    operator_file_publication::{
        after_revocation, assert_tool_error, during_publication, mcp_tool,
    },
    *,
};
use sodashitsu_protocol::pane_invocation::{Failure, Operation, Reply, Target};
use sodashitsu_tasks::machine_operator::project_skill as wire;
use sodashitsu_workspace_files::{FilePath, Version};
use std::path::PathBuf;

const INSTRUCTIONS: &str = "---\nname: scoped\ndescription: B-only skill\n---\nB skill body";
const REFERENCE: &str = "B-only skill reference";

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn skill_publication_withholds_a_complete_catalogue_after_logout() {
    check_skill_publication(false, None).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn skill_publication_stops_an_incomplete_read_reply_after_logout() {
    check_skill_publication(true, None).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires the built sodactl executable in SODA_TEST_SODACTL_BIN"]
async fn skill_publication_mcp_preserves_rpc_id_and_withholds_b_content_after_logout() {
    let binary = PathBuf::from(std::env::var_os("SODA_TEST_SODACTL_BIN").expect("sodactl path"));
    assert!(binary.is_absolute());
    for partial in [false, true] {
        check_skill_publication(partial, Some(&binary)).await;
    }
}

async fn check_skill_publication(partial: bool, sodactl: Option<&Path>) {
    let a = AgentHttpFixture::new().await;
    let (b, requests) = AgentHttpFixture::with_operator_requests().await;
    let skill = b.root.join("project/.agents/skills/scoped");
    fs::create_dir_all(skill.join("references")).unwrap();
    fs::write(skill.join("SKILL.md"), INSTRUCTIONS).unwrap();
    fs::write(skill.join("references/example.md"), REFERENCE).unwrap();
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
    let normal = prompt_reporter(&a, a.pane, a.run).await;
    assert_eq!(
        normal
            .project_exchange(Operation::ProjectSkill, None)
            .await
            .0,
        Reply::Rejected(Failure::StalePane),
    );
    let reporter = prompt_reporter(&a, target.pane_id, target.run_id).await;
    screen.close(None).await.unwrap();

    let list = wire::Operation::List(wire::Kind::Codex);
    let list_input = wire::pane::encode_request(&list).unwrap();
    let (ack, raw) = reporter
        .project_exchange(Operation::ProjectSkill, Some(&list_input))
        .await;
    assert_eq!(ack, Reply::Running(target));
    let wire::Inspection::Listed(catalogue) = wire::pane::parse_reply(&list, &raw).unwrap() else {
        panic!("expected the current B catalogue");
    };
    let [item] = catalogue.skills().as_slice() else {
        panic!("expected one B skill")
    };
    assert_eq!(item.name(), "scoped");
    let read = wire::Operation::Read(
        wire::ReadRequest::new(
            *catalogue.catalogue_id(),
            *item.id(),
            Some(FilePath::parse("references/example.md").unwrap()),
        )
        .unwrap(),
    );
    let input = wire::pane::encode_request(&read).unwrap();
    let (ack, raw) = reporter
        .project_exchange(Operation::ProjectSkill, Some(&input))
        .await;
    assert_eq!(ack, Reply::Running(target));
    let wire::Inspection::Read(asset) = wire::pane::parse_reply(&read, &raw).unwrap() else {
        panic!("expected a B asset");
    };
    assert_eq!(asset.text().as_str(), REFERENCE);
    assert_eq!(asset.version(), &Version::of(REFERENCE.as_bytes()));
    if !partial {
        let location_id =
            |name: &str| Id::parse(launched["location"][name].as_str().unwrap()).unwrap();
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
        skill_relay_requires_the_exact_reply(
            &a,
            &caller,
            Arc::new(run),
            catalogue.clone(),
            &read,
            asset,
        )
        .await;
    }

    if !partial && sodactl.is_none() {
        for partial in [false, true] {
            let (ack, raw) = during_publication(
                &a,
                partial,
                reporter.project_exchange(Operation::ProjectSkill, Some(&input)),
                async {
                    let (ack, raw) = reporter
                        .project_exchange(Operation::ProjectSkill, Some(&list_input))
                        .await;
                    assert_eq!(
                        ack,
                        Reply::Rejected(Failure::Busy),
                        "new list before old skill response"
                    );
                    assert!(raw.is_empty());
                },
            )
            .await;
            assert_eq!(ack, Reply::Running(target));
            assert!(matches!(
                wire::pane::parse_reply(&read, &raw).unwrap(),
                wire::Inspection::Read(data) if data.text().as_str() == REFERENCE
            ));
        }
        let (ack, raw) = reporter
            .project_exchange(Operation::ProjectSkill, Some(&list_input))
            .await;
        assert_eq!(ack, Reply::Running(target));
        assert!(matches!(
            wire::pane::parse_reply(&list, &raw).unwrap(),
            wire::Inspection::Listed(next) if next.catalogue_id() != catalogue.catalogue_id()
        ));
        let (ack, raw) = reporter
            .project_exchange(Operation::ProjectSkill, Some(&input))
            .await;
        assert_eq!(ack, Reply::Running(target));
        assert_eq!(Reply::parse(&raw), Some(Reply::Rejected(Failure::NotFound)));
    }

    if let Some(binary) = sodactl {
        let arguments = if partial {
            json!({
                "operation":"skill","action":"read","catalogue_id":catalogue.catalogue_id(),
                "item_id":item.id(),"path":"references/example.md",
            })
        } else {
            json!({"operation":"skill","action":"list","kind":"codex"})
        };
        let request = mcp_tool(binary, &reporter, "paused-skill", arguments);
        let result = after_revocation(&a, &caller, partial, request).await;
        assert_tool_error(
            &result,
            "ProjectSkillError",
            if partial {
                "project file reply is invalid"
            } else {
                "stale_pane"
            },
        );
    } else {
        let query = if partial {
            (&read, &input)
        } else {
            (&list, &list_input)
        };
        let (ack, raw) = after_revocation(
            &a,
            &caller,
            partial,
            reporter.project_exchange(Operation::ProjectSkill, Some(query.1)),
        )
        .await;
        assert_eq!(ack, Reply::Running(target));
        if partial {
            assert_eq!(raw, b"{");
        } else {
            assert_eq!(
                Reply::parse(&raw),
                Some(Reply::Rejected(Failure::StalePane))
            );
        }
        assert!(wire::pane::parse_reply(query.0, &raw).is_err());
    }
    link.stop();
    assert!(owner.wait().await.complete);
    a.finish().await;
    b.finish().await;
}

async fn skill_relay_requires_the_exact_reply(
    a: &AgentHttpFixture,
    caller: &CallerGrant,
    run: Arc<crate::runtime::panes::BindingRun>,
    catalogue: sodashitsu_work_inspection::InspectReply,
    read: &wire::Operation,
    asset: sodashitsu_work_inspection::ReadReply,
) {
    use crate::runtime::machines::proxy::OperatorFailure;
    use sodashitsu_machines::control::OPERATOR_REQUESTS_CAPABILITY;
    use sodashitsu_tasks::machine_operator::Claim;

    let service = a.server.shared.machines.get().unwrap();
    let new_id = || Id::parse(&id().to_string()).unwrap();
    for mismatch in ["read_id", "kind", "item_id", ""] {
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
        let query = wire::Query {
            workspace_id: Id::parse(&catalogue.workspace_id().to_string()).unwrap(),
            request_id: new_id(),
            run_id: new_id(),
            read_id: new_id(),
        };
        let (operation, result) = if mismatch == "kind" {
            (
                wire::Operation::List(wire::Kind::Codex),
                wire::Inspection::Listed(catalogue.clone()),
            )
        } else {
            (read.clone(), wire::Inspection::Read(asset.clone()))
        };
        let request = wire::Request {
            query,
            claim: Claim::new([82; 32]).unwrap(),
            operation,
        };
        let payload = request.encode().unwrap();
        let mut reply: Value = serde_json::from_str(
            &wire::Reply::new(query, result)
                .encode_for(&request)
                .unwrap(),
        )
        .unwrap();
        match mismatch {
            "read_id" => reply["read_id"] = json!(new_id()),
            "kind" => reply["result"]["kind"] = json!("claude"),
            "item_id" => reply["result"]["item_id"] = json!(new_id()),
            _ => {}
        }
        let slot = Arc::new(tokio::sync::Semaphore::new(1))
            .try_acquire_owned()
            .unwrap();
        let exchange = service.relay.operator_project_skill(
            &pin,
            caller,
            request,
            Arc::new(slot),
            tokio::time::Instant::now() + WAIT,
            Arc::clone(&run),
        );
        let response = reply.to_string();
        let respond =
            respond_to_project_request(&mut remote, realm, wire::PATH, &payload, &response);
        let (received, ()) = tokio::join!(exchange, respond);
        if mismatch.is_empty() {
            assert!(
                matches!(received.unwrap().inspection, wire::Inspection::Read(data) if data.text() == asset.text() && data.version() == asset.version())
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
