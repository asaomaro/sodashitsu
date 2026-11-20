use super::*;
use sodashitsu_tasks::{
    Id,
    machine_operator::{Claim, project_edit::Scope, project_exec as wire},
};
use sodashitsu_workspace_files::RelativePath;
use std::{fs, time::Duration};

#[tokio::test]
async fn operator_project_exec_routes_require_private_post_and_bound_ingestion() {
    let f = Fixture::from_http(AgentHttpFixture::with_project().await).await;
    let mut connection = f.connection().await;
    let realm = connection.realm(Role::TerminalClient).await.realm_id;
    let summary = connection.realm(Role::Summary).await.realm_id;
    assert!(matches!(
        connection
            .try_open(summary, ChannelKind::OperatorRequests)
            .await,
        Err(ErrorCode::Unauthorized)
    ));

    for kind in [wire::Kind::Start, wire::Kind::Status, wire::Kind::Cancel] {
        let raw = json_post(kind.path(), "{}");
        let ordinary_link = connection.http(realm, &raw).await;
        assert!(ordinary_link.starts_with(b"HTTP/1.1 404"));
        let public =
            f.f.client
                .post(format!("{}{}", f.f.server.url(), kind.path()))
                .header("cookie", &f.f.cookie)
                .header("content-type", "application/json")
                .body("{}")
                .send()
                .await
                .unwrap();
        assert_eq!(public.status(), 404);
        let wrong_method = raw.replacen("POST", "GET", 1);
        assert!(
            connection
                .operator_http(realm, &wrong_method)
                .await
                .starts_with(b"HTTP/1.1 404")
        );
        let malformed = connection.operator_http(realm, &raw).await;
        assert!(malformed.starts_with(b"HTTP/1.1 400"));
        assert!(
            std::str::from_utf8(&malformed)
                .unwrap()
                .contains("cache-control: no-store")
        );
        let oversized = json_post(kind.path(), &" ".repeat(kind.request_bytes() + 1));
        assert!(
            connection
                .operator_http(realm, &oversized)
                .await
                .starts_with(b"HTTP/1.1 413")
        );
    }

    let slots = f.shared().operator_exec_bodies.clone();
    let full = slots.clone().try_acquire_many_owned(2).unwrap();
    let start = json_post(wire::Kind::Start.path(), "{}");
    assert!(
        connection
            .operator_http(realm, &start)
            .await
            .starts_with(b"HTTP/1.1 429")
    );
    let status = json_post(wire::Kind::Status.path(), "{}");
    assert!(
        connection
            .operator_http(realm, &status)
            .await
            .starts_with(b"HTTP/1.1 400")
    );
    drop(full);

    let mut slow = connection.open(realm, ChannelKind::OperatorRequests).await;
    let partial = format!(
        "POST {} HTTP/1.1\r\nHost: machine.invalid\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: 256\r\n\r\n{{",
        wire::Kind::Start.path(),
    );
    slow.write_all(partial.as_bytes()).await.unwrap();
    let mut response = Vec::new();
    tokio::time::timeout(Duration::from_secs(4), slow.read_to_end(&mut response))
        .await
        .unwrap()
        .unwrap();
    assert!(response.starts_with(b"HTTP/1.1 408"));
    assert_eq!(slots.available_permits(), 2);
    drop(slow);
    connection.finish().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn operator_project_exec_acceptance_survives_a_lost_http_response() {
    let (fixture, requests) = AgentHttpFixture::with_operator_requests().await;
    let f = Fixture::from_http(fixture).await;
    let mut connection = f.connection().await;
    let realm = connection.realm(Role::TerminalClient).await.realm_id;
    let foreign = connection.realm(Role::TerminalClient).await.realm_id;
    let workspace_id = Id::parse(&f.f.workspace.to_string()).unwrap();
    let request_id = Id::parse(requests[0]["request_id"].as_str().unwrap()).unwrap();
    let (proof, location) = connection
        .launch_operator(realm, workspace_id, request_id)
        .await;
    let scope = Scope {
        workspace_id,
        request_id,
        run_id: location.run,
    };
    let exec_id = Id::parse(&id().to_string()).unwrap();
    let request = |operation| wire::Request {
        expected_input: None,
        scope,
        claim: Claim::new(*proof.bytes()).unwrap(),
        exec_id,
        operation,
    };
    let send = |request: &wire::Request| {
        json_post(request.operation.kind().path(), &request.encode().unwrap())
    };
    let start = request(wire::Operation::Start {
        command: wire::CommandText::new("printf x >> executions; /usr/bin/touch ready; while [ ! -f release ]; do /bin/sleep .02; done; printf output; printf error >&2; exit 23".into()).unwrap(),
        directory: RelativePath::parse("").unwrap(), timeout: wire::Timeout::from_millis(5_000).unwrap(),
    });
    let status = request(wire::Operation::Status);
    let mut wrong = request(wire::Operation::Status);
    wrong.scope.run_id = Id::parse(&id().to_string()).unwrap();
    assert!(
        connection
            .operator_http(realm, &send(&wrong))
            .await
            .starts_with(b"HTTP/1.1 404")
    );

    let project = f.f.root.join("project");
    let mut stream = connection.open(realm, ChannelKind::OperatorRequests).await;
    stream.write_all(send(&start).as_bytes()).await.unwrap();
    stream.shutdown().await.unwrap();
    tokio::time::timeout(Duration::from_secs(3), async {
        while !project.join("ready").is_file() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    let retired = stream.retired();
    stream.abort_unsent();
    drop(stream);
    assert!(
        tokio::time::timeout(Duration::from_secs(2), retired)
            .await
            .unwrap()
    );
    assert!(
        connection
            .operator_http(foreign, &send(&status))
            .await
            .starts_with(b"HTTP/1.1 404")
    );
    assert!(matches!(
        wire::Reply::parse_for(
            &status,
            successful_http_body(&connection.operator_http(realm, &send(&status)).await)
        )
        .unwrap()
        .result,
        wire::State::Accepted
    ));
    let retry = connection.operator_http(realm, &send(&start)).await;
    assert!(matches!(
        wire::Reply::parse_for(&start, successful_http_body(&retry))
            .unwrap()
            .result,
        wire::State::Accepted
    ));
    fs::write(project.join("release"), "").unwrap();
    let result = tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            let response = connection.operator_http(realm, &send(&status)).await;
            let result = wire::Reply::parse_for(&status, successful_http_body(&response))
                .unwrap()
                .result;
            if !matches!(result, wire::State::Accepted) {
                break result;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    let wire::State::Exited { code, output } = result else {
        panic!("expected exit receipt")
    };
    assert_eq!(code, 23);
    assert_eq!(output.stdout, "output");
    assert_eq!(output.stderr, "error");
    assert_eq!(fs::read(project.join("executions")).unwrap(), b"x");

    let close_id = id();
    connection
        .handle
        .send_link(&Control::RealmClose {
            request_id: close_id,
            realm_id: realm,
        })
        .unwrap();
    let event = connection.event().await;
    assert!(
        matches!(event.control, Control::RealmClosed { request_id, realm_id } if request_id == close_id && realm_id == realm)
    );
    event.completion.finish(Ok(()));
    assert!(matches!(
        connection
            .try_open(realm, ChannelKind::OperatorRequests)
            .await,
        Err(ErrorCode::Unauthorized)
    ));
    assert!(
        connection
            .operator_http(foreign, &send(&status))
            .await
            .starts_with(b"HTTP/1.1 404")
    );

    connection.finish().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn operator_project_exec_rejects_replaced_project_after_reply_encoding() {
    let (fixture, requests) = AgentHttpFixture::with_operator_requests().await;
    let f = Fixture::from_http(fixture).await;
    let mut connection = f.connection().await;
    let realm = connection.realm(Role::TerminalClient).await.realm_id;
    let workspace_id = Id::parse(&f.f.workspace.to_string()).unwrap();
    let request_id = Id::parse(requests[0]["request_id"].as_str().unwrap()).unwrap();
    let (proof, location) = connection
        .launch_operator(realm, workspace_id, request_id)
        .await;
    let scope = Scope {
        workspace_id,
        request_id,
        run_id: location.run,
    };
    let exec_id = Id::parse(&id().to_string()).unwrap();
    let request = |operation| wire::Request {
        expected_input: None,
        scope,
        claim: Claim::new(*proof.bytes()).unwrap(),
        exec_id,
        operation,
    };
    let start = request(wire::Operation::Start {
        command: wire::CommandText::new("printf 'prior-project-output'; exit 0".into()).unwrap(),
        directory: RelativePath::parse("").unwrap(),
        timeout: wire::Timeout::from_millis(5_000).unwrap(),
    });
    let status = request(wire::Operation::Status);
    let start_http = json_post(wire::Kind::Start.path(), &start.encode().unwrap());
    let response = connection.operator_http(realm, &start_http).await;
    wire::Reply::parse_for(&start, successful_http_body(&response)).unwrap();
    let status_http = json_post(wire::Kind::Status.path(), &status.encode().unwrap());
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            let response = connection.operator_http(realm, &status_http).await;
            let observed = wire::Reply::parse_for(&status, successful_http_body(&response))
                .unwrap()
                .result;
            if let wire::State::Exited { output, .. } = observed {
                assert_eq!(output.stdout, "prior-project-output");
                break;
            }
            assert!(matches!(observed, wire::State::Accepted));
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();

    let project = f.f.root.join("project");
    let former = f.f.root.join("prior-exec-project");
    let (encoded, release) = f
        .shared()
        .extensions
        .tasks()
        .unwrap()
        .pause_next_exec_publication();
    {
        let response = connection.operator_http(realm, &status_http);
        tokio::pin!(response);
        tokio::select! {
            response = &mut response => panic!("unverified reply reached the channel: {response:?}"),
            entered = tokio::time::timeout(Duration::from_secs(2), encoded) => entered.unwrap().unwrap(),
        }
        fs::rename(&project, &former).unwrap();
        fs::create_dir(&project).unwrap();
        release.send(()).unwrap();
        let rejected = response.await;
        assert!(rejected.starts_with(b"HTTP/1.1 409"));
        assert!(
            !std::str::from_utf8(&rejected)
                .unwrap()
                .contains("prior-project-output")
        );
    }
    fs::remove_dir(&project).unwrap();
    fs::rename(former, project).unwrap();
    assert!(
        connection
            .operator_http(realm, &status_http)
            .await
            .starts_with(b"HTTP/1.1 404")
    );
    connection.finish().await;
    f.finish().await;
}
