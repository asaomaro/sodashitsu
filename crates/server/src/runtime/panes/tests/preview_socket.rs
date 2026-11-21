use super::{Operation, Request, Uuid, child_scope, send_invocation};
use crate::{auth::Secret, runtime::http::AgentHttpFixture};
use sodashitsu_protocol::{
    pane_invocation::{self, Failure, Reply},
    web_preview::{self as preview, Command, PANE_APPS, PANE_REPLY_BYTES, Registration, Selection},
};
use std::{num::NonZeroU16, time::Duration};
use tokio::{
    io::AsyncReadExt,
    net::{UnixStream, unix::SocketAddr},
    time::timeout,
};

async fn invoke(address: &SocketAddr, request: &Request) -> Vec<u8> {
    read_reply(send_invocation(address, &request.encode()).await).await
}

async fn read_reply(socket: UnixStream) -> Vec<u8> {
    let mut output = Vec::new();
    timeout(
        Duration::from_secs(3),
        socket
            .take(PANE_REPLY_BYTES as u64 + 1)
            .read_to_end(&mut output),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(output.len() <= PANE_REPLY_BYTES);
    output
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn preview_socket_returns_stale_before_any_bytes_if_the_run_retires_after_encoding() {
    let f = AgentHttpFixture::new().await;
    let shared = f.server.shared.clone();
    let secret = f.secret();
    let (address, mut request) = child_scope(&f.server, &secret, f.pane).await;
    request.operation = pane_invocation::Operation::Preview(Command::List);
    let gate = shared
        .panes
        .preview_fixture(crate::runtime::panes::PreviewTestPoint::BeforePublication);
    let response = send_invocation(&address, &request.encode()).await;
    timeout(Duration::from_secs(1), gate.ready.notified())
        .await
        .unwrap();
    let lease = shared
        .clients
        .register(&shared.auth, secret.clone())
        .unwrap();
    let grant = lease.grant(&shared.auth).unwrap();
    shared
        .panes
        .call(secret, Operation::Stop(f.pane, f.run, grant))
        .await
        .unwrap();
    gate.resume.notify_one();
    let bytes = read_reply(response).await;
    assert_eq!(
        Reply::parse(&bytes),
        Some(Reply::Rejected(Failure::StalePane)),
        "{bytes:?}"
    );
    drop(lease);
    f.finish().await;
}

async fn another_pane(f: &AgentHttpFixture, secret: &Secret) -> Request {
    let other = f
        .server
        .shared
        .panes
        .call(
            secret.clone(),
            Operation::Create {
                cwd: f.root.to_str().unwrap().to_owned(),
                shell: "/bin/cat".to_owned(),
            },
        )
        .await
        .unwrap();
    child_scope(&f.server, secret, preview_id(&other["pane_id"]))
        .await
        .1
}

fn register(name: &str, port: u16) -> pane_invocation::Operation {
    pane_invocation::Operation::Preview(Command::Register(Registration {
        name: preview::Name::parse(name).unwrap(),
        port: NonZeroU16::new(port).unwrap(),
        replace: false,
    }))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn preview_socket_follows_the_active_run_and_encodes_a_full_list() {
    let f = AgentHttpFixture::new().await;
    let shared = f.server.shared.clone();
    let secret = f.secret();
    let (address, mut owner) = child_scope(&f.server, &secret, f.pane).await;
    owner.operation = register("management", f.server.address().port());
    let reply = invoke(&address, &owner).await;
    assert_eq!(
        preview::parse_pane_reply(&reply, owner.target),
        Some(Err(preview::Failure::Invalid))
    );
    let candidate_port = if f.server.address().port() == 1 {
        65535
    } else {
        1
    };
    for index in 0..PANE_APPS {
        let name = format!("{}{index}", "\u{0001}".repeat(79));
        owner.operation = register(&name, candidate_port);
        let reply = invoke(&address, &owner).await;
        let app = &preview::parse_pane_reply(&reply, owner.target)
            .unwrap()
            .unwrap()["app"];
        assert_eq!(app["name"], name);
        assert_eq!(app["workspace_id"], f.workspace.to_string());
        assert_eq!(app["run_id"], f.run.to_string());
    }
    owner.operation = pane_invocation::Operation::Preview(Command::List);
    let full = invoke(&address, &owner).await;
    assert!(full.len() > pane_invocation::LINE_BYTES);
    let listed = preview::parse_pane_reply(&full, owner.target)
        .unwrap()
        .unwrap();
    assert_eq!(listed["apps"].as_array().unwrap().len(), PANE_APPS);
    let first = &listed["apps"][0];
    let selection = Selection {
        id: preview_id(&first["id"]),
        expected_generation: preview_id(&first["generation"]),
    };

    let mut peer = another_pane(&f, &secret).await;
    peer.operation = pane_invocation::Operation::Preview(Command::Remove(selection));
    let violation = invoke(&address, &peer).await;
    assert_eq!(
        preview::parse_pane_reply(&violation, peer.target),
        Some(Err(preview::Failure::NotFound))
    );
    let after = invoke(&address, &owner).await;
    assert_eq!(
        preview::parse_pane_reply(&after, owner.target),
        Some(Ok(listed))
    );

    for _ in 0..3 {
        let mut filling = another_pane(&f, &secret).await;
        for index in 0..PANE_APPS {
            filling.operation = register(&format!("app-{index}"), candidate_port);
            let bytes = invoke(&address, &filling).await;
            assert!(
                preview::parse_pane_reply(&bytes, filling.target)
                    .unwrap()
                    .is_ok()
            );
        }
    }
    peer.operation = register("free after stop", candidate_port);
    let full = invoke(&address, &peer).await;
    assert_eq!(
        preview::parse_pane_reply(&full, peer.target),
        Some(Err(preview::Failure::Capacity))
    );

    let lease = shared
        .clients
        .register(&shared.auth, secret.clone())
        .unwrap();
    let grant = lease.grant(&shared.auth).unwrap();
    shared
        .panes
        .call(secret.clone(), Operation::Stop(f.pane, f.run, grant))
        .await
        .unwrap();
    let freed = invoke(&address, &peer).await;
    assert!(
        preview::parse_pane_reply(&freed, peer.target)
            .unwrap()
            .is_ok()
    );
    shared
        .panes
        .call(secret.clone(), Operation::Start(f.pane))
        .await
        .unwrap();
    let (_, mut fresh) = child_scope(&f.server, &secret, f.pane).await;
    let stale = invoke(&address, &owner).await;
    assert_eq!(
        Reply::parse(&stale),
        Some(Reply::Rejected(Failure::StalePane))
    );
    fresh.operation = pane_invocation::Operation::Preview(Command::Stop(selection));
    let no_app = invoke(&address, &fresh).await;
    assert_eq!(
        preview::parse_pane_reply(&no_app, fresh.target),
        Some(Err(preview::Failure::NotFound))
    );
    fresh.operation = pane_invocation::Operation::Preview(Command::List);
    let empty = invoke(&address, &fresh).await;
    assert_eq!(
        preview::parse_pane_reply(&empty, fresh.target),
        Some(Ok(serde_json::json!({"apps":[]})))
    );
    fresh.operation = register("new run", candidate_port);
    let added = invoke(&address, &fresh).await;
    let app = &preview::parse_pane_reply(&added, fresh.target)
        .unwrap()
        .unwrap()["app"];
    assert_ne!(preview_id(&app["id"]), selection.id);
    drop(lease);
    f.finish().await;
}

fn preview_id(value: &serde_json::Value) -> Uuid {
    pane_invocation::parse_id(value.as_str().unwrap()).unwrap()
}
