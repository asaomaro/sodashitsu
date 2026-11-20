use super::*;
use sodashitsu_tasks::{
    Id,
    machine_operator::{Claim, project_skill as wire},
};
use sodashitsu_work_inspection::{self as core, Kind, ReadRequest};

#[tokio::test]
async fn operator_project_skill_bridge_has_dedicated_scope_and_typed_results() {
    let (fixture, requests) = AgentHttpFixture::with_operator_requests().await;
    let f = Fixture::from_http(fixture).await;
    let mut connection = f.connection().await;
    let realm = connection.realm(Role::TerminalClient).await.realm_id;
    let summary = connection.realm(Role::Summary).await.realm_id;
    assert!(matches!(
        connection
            .try_open(summary, ChannelKind::OperatorRequests)
            .await,
        Err(ErrorCode::Unauthorized)
    ));

    let malformed = json_post(wire::PATH, "{}");
    assert!(
        connection
            .http(realm, &malformed)
            .await
            .starts_with(b"HTTP/1.1 404")
    );
    assert!(
        connection
            .operator_http(realm, &malformed)
            .await
            .starts_with(b"HTTP/1.1 400")
    );
    let public =
        f.f.client
            .post(format!("{}{}", f.f.server.url(), wire::PATH))
            .header("cookie", &f.f.cookie)
            .header("content-type", "application/json")
            .body("{}")
            .send()
            .await
            .unwrap();
    assert_eq!(public.status(), 404);
    assert!(
        connection
            .operator_http(
                realm,
                &json_post(wire::PATH, &" ".repeat(wire::REQUEST_BYTES + 1))
            )
            .await
            .starts_with(b"HTTP/1.1 413")
    );

    let workspace_id = Id::parse(&f.f.workspace.to_string()).unwrap();
    let request_id = Id::parse(requests[0]["request_id"].as_str().unwrap()).unwrap();
    let (claim, location) = connection
        .launch_operator(realm, workspace_id, request_id)
        .await;
    let source = f.f.root.join("project/.agents/skills/example");
    std::fs::create_dir_all(&source).unwrap();
    let body = "---\nname: example\ndescription: scoped\n---\nB content";
    std::fs::write(source.join("SKILL.md"), body).unwrap();
    let request = |operation| wire::Request {
        query: wire::Query {
            workspace_id,
            request_id,
            run_id: location.run,
            read_id: Id::parse(&id().to_string()).unwrap(),
        },
        claim: Claim::new(*claim.bytes()).unwrap(),
        operation,
    };
    let send = |request: &wire::Request| json_post(wire::PATH, &request.encode().unwrap());
    let list = request(wire::Operation::List(Kind::Codex));
    let received = connection.operator_http(realm, &send(&list)).await;
    let wire::Inspection::Listed(catalogue) =
        wire::Reply::parse_for(&list, successful_http_body(&received))
            .unwrap()
            .inspection
    else {
        panic!("expected B catalogue");
    };
    assert_eq!(catalogue.skills().len(), 1);
    let item = &catalogue.skills()[0];
    assert_eq!(item.source().role(), &core::Role::Project);
    assert_eq!(item.source().ancestor(), &Some(0));
    let read = request(wire::Operation::Read(
        ReadRequest::new(*catalogue.catalogue_id(), *item.id(), None).unwrap(),
    ));
    let received = connection.operator_http(realm, &send(&read)).await;
    assert!(matches!(
        wire::Reply::parse_for(&read, successful_http_body(&received)).unwrap().inspection,
        wire::Inspection::Read(data) if data.text().as_str() == body
    ));
    let shared = f.shared();
    let tasks = shared.extensions.tasks().unwrap();
    let selected = |catalogue: &core::InspectReply| {
        wire::Operation::Read(
            ReadRequest::new(*catalogue.catalogue_id(), *catalogue.skills()[0].id(), None).unwrap(),
        )
    };
    let mut current = catalogue;
    // Deliberately fill both shared physical slots only after the new list was encoded.
    let mut stream = connection.open(realm, ChannelKind::OperatorRequests).await;
    let (encoded, release) = tasks.pause_next_skill_reply_after_encoding();
    stream.write_all(send(&list).as_bytes()).await.unwrap();
    stream.shutdown().await.unwrap();
    let wait = std::time::Duration::from_secs(2);
    tokio::time::timeout(wait, encoded).await.unwrap().unwrap();
    let occupied = tasks.hold_operator_project_io_for_test();
    release.send(()).unwrap();
    let mut unavailable = Vec::new();
    tokio::time::timeout(wait, stream.read_to_end(&mut unavailable))
        .await
        .unwrap()
        .unwrap();
    assert!(unavailable.starts_with(b"HTTP/1.1 503"), "{unavailable:?}");
    drop(occupied);
    let preserved = request(selected(&current));
    let observed = connection.operator_http(realm, &send(&preserved)).await;
    assert!(
        observed.starts_with(b"HTTP/1.1 200"),
        "old catalogue after failed publication: {observed:?}"
    );
    assert!(matches!(
        wire::Reply::parse_for(&preserved, successful_http_body(&observed))
            .unwrap()
            .inspection,
        wire::Inspection::Read(data) if data.text().as_str() == body
    ));

    for reading in [false, true] {
        let operation = if reading {
            selected(&current)
        } else {
            wire::Operation::List(Kind::Codex)
        };
        let waiting = request(operation);
        let mut stream = connection.open(realm, ChannelKind::OperatorRequests).await;
        let (encoded, release) = tasks.pause_next_skill_reply_after_encoding();
        stream.write_all(send(&waiting).as_bytes()).await.unwrap();
        stream.shutdown().await.unwrap();
        tokio::time::timeout(std::time::Duration::from_secs(2), encoded)
            .await
            .unwrap()
            .unwrap();

        let replacement = request(wire::Operation::List(Kind::Codex));
        let response = connection.operator_http(realm, &send(&replacement)).await;
        let wire::Inspection::Listed(newer) =
            wire::Reply::parse_for(&replacement, successful_http_body(&response))
                .unwrap()
                .inspection
        else {
            panic!("expected a replacement catalogue");
        };
        assert_ne!(newer.catalogue_id(), current.catalogue_id());
        release.send(()).unwrap();
        let mut rejected = Vec::new();
        tokio::time::timeout(
            std::time::Duration::from_secs(2),
            stream.read_to_end(&mut rejected),
        )
        .await
        .unwrap()
        .unwrap();
        assert!(rejected.starts_with(b"HTTP/1.1 404"), "{rejected:?}");
        let rejected = std::str::from_utf8(&rejected).unwrap();
        assert!(!rejected.contains("B content") && !rejected.contains("example"));
        assert!(!rejected.contains(&current.catalogue_id().to_string()));
        current = newer;
    }

    let read = request(selected(&current));
    let root = f.f.root.join("project");
    let parked = f.f.root.join("parked-original");
    std::fs::rename(&root, &parked).unwrap();
    let missing = connection.operator_http(realm, &send(&read)).await;
    std::fs::rename(parked, root).unwrap();
    assert!(missing.starts_with(b"HTTP/1.1 409"), "{missing:?}");
    let restored = connection.operator_http(realm, &send(&read)).await;
    assert!(restored.starts_with(b"HTTP/1.1 404"), "{restored:?}");
    let second_id = Id::parse(requests[1]["request_id"].as_str().unwrap()).unwrap();
    let (claim, second) = connection
        .launch_operator(realm, workspace_id, second_id)
        .await;
    let second_request = |operation| wire::Request {
        query: wire::Query {
            workspace_id,
            request_id: second_id,
            run_id: second.run,
            read_id: Id::parse(&id().to_string()).unwrap(),
        },
        claim: Claim::new(*claim.bytes()).unwrap(),
        operation,
    };
    let list = second_request(wire::Operation::List(Kind::Codex));
    let response = connection.operator_http(realm, &send(&list)).await;
    let wire::Inspection::Listed(second_catalogue) =
        wire::Reply::parse_for(&list, successful_http_body(&response))
            .unwrap()
            .inspection
    else {
        panic!("expected a catalogue for the second dependency");
    };
    let second_read = second_request(selected(&second_catalogue));
    let root = f.f.root.join("project");
    let saved = f.f.root.join("saved-project");
    std::fs::rename(&root, &saved).unwrap();
    let substitute = root.join(".agents/skills/example");
    std::fs::create_dir_all(&substitute).unwrap();
    std::fs::write(substitute.join("SKILL.md"), "substituted body").unwrap();
    let changed = connection.operator_http(realm, &send(&second_read)).await;
    std::fs::rename(&root, f.f.root.join("substitute-project")).unwrap();
    std::fs::rename(saved, root).unwrap();
    assert!(changed.starts_with(b"HTTP/1.1 409"), "{changed:?}");
    assert!(
        !std::str::from_utf8(&changed)
            .unwrap()
            .contains("substituted body")
    );
    let restored = connection.operator_http(realm, &send(&second_read)).await;
    assert!(restored.starts_with(b"HTTP/1.1 404"), "{restored:?}");
    connection.finish().await;
    f.finish().await;
}
