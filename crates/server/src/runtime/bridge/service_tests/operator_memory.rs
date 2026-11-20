use super::*;
use crate::runtime::work_binding::memory::WriteStage;
use serde_json::json;
use sodashitsu_protocol::work_memory::{Action, ContentVersion, Name, Reply, TEXT_BYTES, Text};
use sodashitsu_tasks::{
    Id,
    machine_operator::{Claim, project_edit, project_memory as wire},
};
use sodashitsu_workspace_files::Version;
use std::{fs, os::unix::fs::PermissionsExt, time::Duration};

const WAIT: Duration = Duration::from_secs(3);

fn request(scope: project_edit::Scope, claim: &Claim, action: Action) -> wire::Request {
    wire::Request {
        scope,
        operation_id: Id::parse(&id().to_string()).unwrap(),
        claim: Claim::new(*claim.bytes()).unwrap(),
        action: Arc::new(action),
    }
}

fn name(name: &str) -> Name {
    Name::new(name.to_owned()).unwrap()
}

fn write(file: &str, contents: &str, version: Option<ContentVersion>) -> Action {
    Action::Write {
        name: name(file),
        text: Text::new(contents.to_owned()).unwrap(),
        expected_version: version,
    }
}

fn send(request: &wire::Request) -> String {
    json_post(
        wire::Kind::for_action(&request.action).path(),
        &request.encode().unwrap(),
    )
}

async fn reply(
    connection: &mut Connection,
    realm: Uuid,
    request: &wire::Request,
) -> wire::ResultBody {
    let response = connection.operator_http(realm, &send(request)).await;
    wire::parse_reply(request, successful_http_body(&response)).unwrap()
}

async fn complete(stream: &mut super::super::stream::MuxStream) -> Vec<u8> {
    let mut response = Vec::new();
    tokio::time::timeout(WAIT, stream.read_to_end(&mut response))
        .await
        .unwrap()
        .unwrap();
    response
}

async fn open_request(
    connection: &mut Connection,
    realm: Uuid,
    request: &wire::Request,
) -> super::super::stream::MuxStream {
    let mut stream = connection.open(realm, ChannelKind::OperatorRequests).await;
    stream.write_all(send(request).as_bytes()).await.unwrap();
    stream.shutdown().await.unwrap();
    stream
}

async fn competing(
    connection: &mut Connection,
    realm: Uuid,
    first: &wire::Request,
    second: &wire::Request,
) -> (wire::ResultBody, wire::ResultBody) {
    let mut one = connection.open(realm, ChannelKind::OperatorRequests).await;
    let mut two = connection.open(realm, ChannelKind::OperatorRequests).await;
    let run = async |request: &wire::Request, stream: &mut super::super::stream::MuxStream| {
        stream.write_all(send(request).as_bytes()).await.unwrap();
        stream.shutdown().await.unwrap();
        let raw = complete(stream).await;
        wire::parse_reply(request, successful_http_body(&raw)).unwrap()
    };
    tokio::join!(run(first, &mut one), run(second, &mut two))
}

fn note(path: &std::path::Path, content: &[u8]) {
    fs::write(path, content).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn operator_project_memory_bridge_uses_the_original_b_pane_and_serializes_commits() {
    let (fixture, requests) = AgentHttpFixture::with_shared_origin_operator_requests().await;
    let f = Fixture::from_http(fixture).await;
    let mut connection = f.connection().await;
    let realm = connection.realm(Role::TerminalClient).await.realm_id;
    let workspace_id = Id::parse(&f.f.workspace.to_string()).unwrap();
    let request_id =
        |index: usize| Id::parse(requests[index]["request_id"].as_str().unwrap()).unwrap();
    let (first_claim, first) = connection
        .launch_operator(realm, workspace_id, request_id(0))
        .await;
    let next =
        f.f.call_operator_fixture(
            sodashitsu_tasks::extension_operator::REQUEST_METHOD,
            json!({
                "pane_id": requests[0]["pane_id"],
                "instance_id": requests[0]["instance_id"],
                "kind": "codex",
                "task_file": "task-followup.md",
            }),
            WAIT,
        )
        .await;
    assert_eq!(next["state"], "pending", "{next:?}");
    assert_eq!(requests[0]["pane_id"], next["pane_id"]);
    let next_id = Id::parse(next["request_id"].as_str().unwrap()).unwrap();
    let (second_claim, second) = connection
        .launch_operator(realm, workspace_id, next_id)
        .await;
    let (foreign_claim, unrelated) = connection
        .launch_operator(realm, workspace_id, request_id(1))
        .await;
    assert_ne!(requests[0]["pane_id"], requests[1]["pane_id"]);
    let unrelated = |action| {
        request(
            project_edit::Scope {
                workspace_id,
                request_id: request_id(1),
                run_id: unrelated.run,
            },
            &foreign_claim,
            action,
        )
    };
    let first = |action| {
        request(
            project_edit::Scope {
                workspace_id,
                request_id: request_id(0),
                run_id: first.run,
            },
            &first_claim,
            action,
        )
    };
    let second = |action| {
        request(
            project_edit::Scope {
                workspace_id,
                request_id: next_id,
                run_id: second.run,
            },
            &second_claim,
            action,
        )
    };

    let write_path = wire::Kind::Write.path();
    let write_req = first(write("note.md", "", None));
    assert!(
        connection
            .http(realm, &send(&write_req))
            .await
            .starts_with(b"HTTP/1.1 404")
    );
    assert_eq!(
        f.f.client
            .post(format!("{}{}", f.f.server.url(), write_path))
            .header("cookie", &f.f.cookie)
            .json(&json!({}))
            .send()
            .await
            .unwrap()
            .status(),
        404
    );
    let mut wrong = first(write("note.md", "", None));
    wrong.scope.run_id = Id::parse(&id().to_string()).unwrap();
    assert!(
        connection
            .operator_http(realm, &send(&wrong))
            .await
            .starts_with(b"HTTP/1.1 404")
    );
    let project = f.f.root.join("project");
    assert!(!project.join(".soda/agent-memory").exists());

    let other_create = second(write("note.md", "competing creation", None));
    let (one, two) = competing(&mut connection, realm, &write_req, &other_create).await;
    let (original, version) = match (one, two) {
        (
            Ok(Reply::Written {
                content_version, ..
            }),
            Err(wire::Failure::Conflict),
        ) => ("", content_version),
        (
            Err(wire::Failure::Conflict),
            Ok(Reply::Written {
                content_version, ..
            }),
        ) => ("competing creation", content_version),
        _ => panic!("expected exactly one memo creation"),
    };
    let origin = project
        .join(".soda/agent-memory")
        .join(requests[0]["pane_id"].as_str().unwrap());
    let foreign = origin.with_file_name(requests[1]["pane_id"].as_str().unwrap());
    fs::create_dir(&foreign).unwrap();
    fs::set_permissions(&foreign, fs::Permissions::from_mode(0o700)).unwrap();
    note(&foreign.join("note.md"), b"another B pane");
    assert!(matches!(
        reply(&mut connection, realm, &unrelated(Action::Read { name: name("note.md") })).await,
        Ok(Reply::Read { text, .. }) if text.as_str() == "another B pane"
    ));
    assert_eq!(
        fs::read(origin.join("note.md")).unwrap(),
        original.as_bytes()
    );
    let records =
        f.f.server
            .shared
            .extensions
            .tasks()
            .unwrap()
            .probe_next_memory_records_lock();
    assert!(matches!(
        reply(&mut connection, realm, &second(Action::Read { name: name("note.md") })).await,
        Ok(Reply::Read { text, content_version, .. }) if text.as_str() == original && content_version == version
    ));
    assert!(
        records.await.unwrap(),
        "checking the memory area must leave the operator records unlocked"
    );
    assert!(matches!(
        reply(&mut connection, realm, &first(Action::List)).await,
        Ok(Reply::Listed(entries)) if entries == [name("note.md")]
    ));

    let first_update = first(write("note.md", "one", Some(version.clone())));
    let second_update = second(write("note.md", "two", Some(version)));
    let (one, two) = competing(&mut connection, realm, &first_update, &second_update).await;
    let version = match (one, two) {
        (
            Ok(Reply::Written {
                content_version, ..
            }),
            Err(wire::Failure::Conflict),
        )
        | (
            Err(wire::Failure::Conflict),
            Ok(Reply::Written {
                content_version, ..
            }),
        ) => content_version,
        _ => panic!("expected exactly one update with a common version"),
    };
    assert_eq!(
        Version::of(&fs::read(origin.join("note.md")).unwrap()).as_str(),
        version.as_str()
    );

    let max = "\x1b".repeat(TEXT_BYTES);
    let write_max = first(write("note.md", &max, Some(version)));
    let Ok(Reply::Written {
        content_version: version,
        ..
    }) = reply(&mut connection, realm, &write_max).await
    else {
        panic!("the maximum write must fit the B service");
    };
    let mut invalid: serde_json::Value =
        serde_json::from_str(&write_max.encode().unwrap()).unwrap();
    invalid["text"] = json!(format!("{max}a"));
    assert!(
        connection
            .operator_http(realm, &json_post(write_path, &invalid.to_string()))
            .await
            .starts_with(b"HTTP/1.1 413")
    );
    assert!(matches!(
        reply(&mut connection, realm, &second(Action::Read { name: name("note.md") })).await,
        Ok(Reply::Read { text, content_version, .. }) if text.as_str() == max && content_version == version
    ));
    assert_eq!(
        fs::read(foreign.join("note.md")).unwrap(),
        b"another B pane"
    );
    for index in 0..198 {
        note(&origin.join(format!("fixture-{index}.txt")), b"x");
    }
    let (one, two) = competing(
        &mut connection,
        realm,
        &first(write("capacity-a", "a", None)),
        &second(write("capacity-b", "b", None)),
    )
    .await;
    assert!(matches!(
        (one, two),
        (Ok(Reply::Written { .. }), Err(wire::Failure::ResourceLimit))
            | (Err(wire::Failure::ResourceLimit), Ok(Reply::Written { .. }))
    ));
    assert_eq!(fs::read_dir(&origin).unwrap().count(), 200);
    assert_eq!(fs::read(origin.join("note.md")).unwrap(), max.as_bytes());
    connection.finish().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn operator_project_memory_bridge_holds_shared_slots_and_refuses_replaced_areas() {
    let (fixture, requests) = AgentHttpFixture::with_operator_requests().await;
    let f = Fixture::from_http(fixture).await;
    let mut connection = f.connection().await;
    let realm = connection.realm(Role::TerminalClient).await.realm_id;
    let workspace_id = Id::parse(&f.f.workspace.to_string()).unwrap();
    let request_id = Id::parse(requests[0]["request_id"].as_str().unwrap()).unwrap();
    let (claim, location) = connection
        .launch_operator(realm, workspace_id, request_id)
        .await;
    let make = |action| {
        request(
            project_edit::Scope {
                workspace_id,
                request_id,
                run_id: location.run,
            },
            &claim,
            action,
        )
    };
    let shared = f.shared();
    let tasks = shared.extensions.tasks().unwrap();

    let mut edit_body = connection.open(realm, ChannelKind::OperatorRequests).await;
    let edit_seed = json_post(project_edit::Kind::Save.path(), &" ".repeat(4096));
    let memory_seed = json_post(wire::Kind::Write.path(), &" ".repeat(4096));
    let partial = |request: &str| request[..request.find("\r\n\r\n").unwrap() + 5].to_owned();
    edit_body
        .write_all(partial(&edit_seed).as_bytes())
        .await
        .unwrap();
    let mut memory_body = connection.open(realm, ChannelKind::OperatorRequests).await;
    memory_body
        .write_all(partial(&memory_seed).as_bytes())
        .await
        .unwrap();
    tokio::time::timeout(WAIT, async {
        while shared.operator_write_bodies.available_permits() != 0 {
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    })
    .await
    .unwrap();
    let initial = make(write("note.md", "original", None));
    assert!(
        connection
            .operator_http(realm, &send(&initial))
            .await
            .starts_with(b"HTTP/1.1 429")
    );
    edit_body.shutdown().await.unwrap();
    memory_body.shutdown().await.unwrap();
    let _ = tokio::join!(complete(&mut edit_body), complete(&mut memory_body));
    assert_eq!(shared.operator_write_bodies.available_permits(), 2);
    assert!(!f.f.root.join("project/.soda/agent-memory").exists());

    let held = tasks.hold_operator_project_io_for_test();
    assert!(
        connection
            .operator_http(realm, &send(&initial))
            .await
            .starts_with(b"HTTP/1.1 503")
    );
    drop(held);
    let Ok(Reply::Written {
        content_version: version,
        ..
    }) = reply(&mut connection, realm, &initial).await
    else {
        panic!("the file must be created after both budgets are released");
    };
    let origin =
        f.f.root
            .join("project/.soda/agent-memory")
            .join(requests[0]["pane_id"].as_str().unwrap());
    let parked = origin.with_file_name("parked");
    let update = make(write(
        "note.md",
        "must not overwrite",
        Some(version.clone()),
    ));
    let (entered, release) =
        tasks.pause_next_operator_memory_commit(WriteStage::BeforeCommitValidation);
    let mut stream = open_request(&mut connection, realm, &update).await;
    tokio::time::timeout(WAIT, entered).await.unwrap().unwrap();
    fs::rename(&origin, &parked).unwrap();
    fs::create_dir(&origin).unwrap();
    fs::set_permissions(&origin, fs::Permissions::from_mode(0o700)).unwrap();
    note(&origin.join("note.md"), b"new area");
    release.send(()).unwrap();
    let raw = complete(&mut stream).await;
    assert!(matches!(
        wire::parse_reply(&update, successful_http_body(&raw)),
        Ok(Err(wire::Failure::Conflict))
    ));
    assert_eq!(fs::read(origin.join("note.md")).unwrap(), b"new area");
    assert_eq!(fs::read(parked.join("note.md")).unwrap(), b"original");

    fs::rename(&origin, origin.with_file_name("replacement")).unwrap();
    fs::rename(&parked, &origin).unwrap();
    let read = make(Action::Read {
        name: name("note.md"),
    });
    let (entered, release) = tasks.pause_next_memory_names_recheck();
    let mut stream = open_request(&mut connection, realm, &read).await;
    tokio::time::timeout(WAIT, entered).await.unwrap().unwrap();
    fs::rename(&origin, &parked).unwrap();
    fs::create_dir(&origin).unwrap();
    fs::set_permissions(&origin, fs::Permissions::from_mode(0o700)).unwrap();
    note(
        &origin.join("note.md"),
        b"changed after preliminary witness",
    );
    release.send(()).unwrap();
    let raw = complete(&mut stream).await;
    assert!(
        raw.starts_with(b"HTTP/1.1 409"),
        "must reject the replacement after the preliminary witness"
    );
    assert!(
        !raw.windows(b"original".len())
            .any(|text| text == b"original")
    );
    assert!(matches!(
        reply(&mut connection, realm, &read).await,
        Ok(Reply::Read { text, .. }) if text.as_str() == "changed after preliminary witness"
    ));
    fs::rename(&origin, origin.with_file_name("after-witness")).unwrap();
    fs::rename(&parked, &origin).unwrap();

    for write_note in [false, true] {
        let action = if write_note {
            write("note.md", "new placement", Some(version.clone()))
        } else {
            Action::Read {
                name: name("note.md"),
            }
        };
        let request = make(action);
        let (entered, resume) = tasks.pause_next_memory_reply_after_encoding();
        let mut stream = open_request(&mut connection, realm, &request).await;
        tokio::time::timeout(WAIT, entered).await.unwrap().unwrap();
        let observed = if write_note {
            "new placement"
        } else {
            "original"
        };
        assert_eq!(
            fs::read(origin.join("note.md")).unwrap(),
            observed.as_bytes()
        );
        let replacement = origin.with_file_name("replacement");
        fs::rename(&origin, &parked).unwrap();
        fs::rename(&replacement, &origin).unwrap();
        resume.send(()).unwrap();
        let denied = complete(&mut stream).await;
        assert!(
            denied.starts_with(b"HTTP/1.1 409"),
            "memo area changed before publication"
        );
        assert!(
            !denied
                .windows(observed.len())
                .any(|bytes| bytes == observed.as_bytes())
        );
        assert_eq!(fs::read(origin.join("note.md")).unwrap(), b"new area");
        assert_eq!(
            fs::read(parked.join("note.md")).unwrap(),
            observed.as_bytes()
        );
        fs::rename(&origin, replacement).unwrap();
        fs::rename(&parked, &origin).unwrap();
    }
    let version = ContentVersion::new(Version::of(b"new placement").as_str().to_owned()).unwrap();
    let next = make(write("note.md", "placed", Some(version)));
    let (entered, release) = tasks.pause_next_memory_reply_after_encoding();
    let mut stream = open_request(&mut connection, realm, &next).await;
    tokio::time::timeout(WAIT, entered).await.unwrap().unwrap();
    assert_eq!(fs::read(origin.join("note.md")).unwrap(), b"placed");
    let root = f.f.root.join("project");
    let renamed = f.f.root.join("previous-project");
    fs::rename(&root, &renamed).unwrap();
    fs::create_dir(&root).unwrap();
    release.send(()).unwrap();
    let rejected = complete(&mut stream).await;
    assert!(rejected.starts_with(b"HTTP/1.1 409"));
    assert!(!rejected.windows(6).any(|window| window == b"placed"));
    assert!(!root.join(".soda").exists());
    assert_eq!(
        fs::read(
            renamed
                .join(origin.strip_prefix(&root).unwrap())
                .join("note.md")
        )
        .unwrap(),
        b"placed"
    );
    connection.finish().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn operator_project_memory_holds_its_physical_slot_after_the_observer_is_cancelled() {
    use sodashitsu_tasks::machine_operator::{self, project_read};

    let (fixture, requests) = AgentHttpFixture::with_operator_requests().await;
    let f = Fixture::from_http(fixture).await;
    let mut connection = f.connection().await;
    let realm = connection.realm(Role::TerminalClient).await.realm_id;
    let workspace_id = Id::parse(&f.f.workspace.to_string()).unwrap();
    let request_id = Id::parse(requests[0]["request_id"].as_str().unwrap()).unwrap();
    let (claim, location) = connection
        .launch_operator(realm, workspace_id, request_id)
        .await;
    let scope = project_edit::Scope {
        workspace_id,
        request_id,
        run_id: location.run,
    };
    let tasks = f.f.server.shared.extensions.tasks().unwrap();
    let (entered, release) = tasks.pause_next_operator_memory_commit(WriteStage::AfterReplacement);
    let writing = open_request(
        &mut connection,
        realm,
        &request(scope, &claim, write("note.md", "one placement", None)),
    )
    .await;
    tokio::time::timeout(WAIT, entered).await.unwrap().unwrap();
    let note_path =
        f.f.root
            .join("project/.soda/agent-memory")
            .join(requests[0]["pane_id"].as_str().unwrap())
            .join("note.md");
    assert_eq!(fs::read(&note_path).unwrap(), b"one placement");
    let closed = writing.retired();
    writing.abort_unsent();
    drop(writing);
    assert!(tokio::time::timeout(WAIT, closed).await.unwrap());

    let file = machine_operator::Request::ProjectRead(project_read::Request {
        query: project_read::Query {
            workspace_id,
            request_id,
            run_id: location.run,
            read_id: Id::parse(&id().to_string()).unwrap(),
            path: project_read::Path::parse("task.md").unwrap(),
        },
        claim: Claim::new(*claim.bytes()).unwrap(),
    });
    let (observing, resume) = tasks.pause_next_operator_observation();
    let mut other = connection.open(realm, ChannelKind::OperatorRequests).await;
    let request_file = json_post(machine_operator::PATH, &file.encode().unwrap());
    other.write_all(request_file.as_bytes()).await.unwrap();
    other.shutdown().await.unwrap();
    tokio::time::timeout(WAIT, observing)
        .await
        .unwrap()
        .unwrap();
    let read = request(
        scope,
        &claim,
        Action::Read {
            name: name("note.md"),
        },
    );
    let blocked = connection.operator_http(realm, &send(&read)).await;
    assert!(
        blocked.starts_with(b"HTTP/1.1 503"),
        "the cancelled memo worker released its physical slot early"
    );
    assert_eq!(fs::read(&note_path).unwrap(), b"one placement");
    resume.send(()).unwrap();
    assert!(complete(&mut other).await.starts_with(b"HTTP/1.1 200"));
    release.send(()).unwrap();
    assert!(matches!(
        reply(&mut connection, realm, &read).await,
        Ok(Reply::Read { text, content_version, .. }) if text.as_str() == "one placement"
            && content_version.as_str() == Version::of(b"one placement").as_str()
    ));
    connection.finish().await;
    f.finish().await;
}
