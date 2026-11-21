use super::{
    pane_question_ws::{Socket, another_cookie},
    transfer_ws::logout,
    *,
};
use crate::runtime::panes::PreviewTestPoint;
use std::time::Duration;
use tokio::time::timeout;

fn params(f: &AgentHttpFixture) -> Value {
    json!({"workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run})
}

fn registration(f: &AgentHttpFixture, name: &str, port: u16) -> Value {
    let mut request = params(f);
    request["name"] = json!(name);
    request["port"] = json!(port);
    request
}

fn reject(reply: Value, code: &str) {
    assert_eq!(reply["error"], json!({"code":code}), "{reply}");
    assert!(reply.get("result").is_none());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn preview_ws_shares_pane_candidates_and_rejects_wrong_scope_or_generation() {
    let f = AgentHttpFixture::new().await;
    let mut socket = Socket::open(&f, &f.cookie).await;
    let mut invalid = params(&f);
    invalid["run_id"] = json!(Uuid::new_v4());
    reject(
        socket.call("preview_list", Some(invalid)).await,
        "preview_changed",
    );
    let port = if f.server.address().port() == 5173 {
        5174
    } else {
        5173
    };
    reject(
        socket
            .call(
                "preview_register",
                Some(registration(&f, "management", f.server.address().port())),
            )
            .await,
        "invalid_request",
    );
    let original = socket
        .call("preview_register", Some(registration(&f, "frontend", port)))
        .await;
    let app = &original["result"]["app"];
    assert_eq!(app["pane_id"], f.pane.to_string());
    assert_eq!(app["run_id"], f.run.to_string());
    assert_eq!(app["port"], port);
    assert_eq!(app["state"], "registered");

    let (address, mut request) = child_scope(&f.server, &f.secret(), f.pane).await;
    request.operation = Invocation::Preview(sodashitsu_protocol::web_preview::Command::List);
    let mut pane = send_invocation(&address, &request.encode()).await;
    let output = reply(&mut pane).await;
    assert_eq!(
        sodashitsu_protocol::web_preview::parse_pane_reply(&output, request.target),
        Some(Ok(json!({"apps":[app]}))),
    );

    let mut replacement = registration(&f, "frontend", port + 2);
    replacement["replace"] = json!(true);
    let replaced = socket.call("preview_register", Some(replacement)).await;
    assert_eq!(replaced["result"]["app"]["id"], app["id"]);
    assert_ne!(replaced["result"]["app"]["generation"], app["generation"]);
    let mut stale = params(&f);
    stale["id"] = app["id"].clone();
    stale["expected_generation"] = app["generation"].clone();
    reject(
        socket.call("preview_remove", Some(stale)).await,
        "preview_changed",
    );
    assert_eq!(
        socket.call("preview_list", Some(params(&f))).await["result"],
        json!({"apps":[replaced["result"]["app"]]}),
    );
    socket.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn preview_ws_cancellation_distinguishes_pending_and_committed_effects() {
    let f = AgentHttpFixture::new().await;
    let panes = &f.server.shared.panes;
    let witness_cookie = another_cookie(&f).await;
    let mut witness = Socket::open(&f, &witness_cookie).await;
    let mut original = Socket::open(&f, &f.cookie).await;
    let gate = panes.preview_fixture(PreviewTestPoint::BeforeCommit);
    let port = if f.server.address().port() == 5173 {
        5174
    } else {
        5173
    };
    original
        .send_call(
            "preview_register",
            Some(registration(&f, "never committed", port)),
        )
        .await;
    timeout(Duration::from_secs(2), gate.ready.notified())
        .await
        .unwrap();
    let closing = f.server.shared.questions.gate_screen_close();
    original.send_close().await;
    timeout(Duration::from_secs(2), closing.entered.notified())
        .await
        .unwrap();
    assert!(f.server.shared.clients.is_live_connection(&original.id));
    assert!(gate.admission.get().unwrap().lock_open().is_none());
    gate.resume.notify_one();
    closing.resume.notify_one();
    drop(original);
    assert_eq!(
        witness.call("preview_list", Some(params(&f))).await["result"],
        json!({"apps":[]})
    );

    let original_cookie = another_cookie(&f).await;
    let mut original = Socket::open(&f, &original_cookie).await;
    let gate = panes.preview_fixture(PreviewTestPoint::BeforePublication);
    let id = original
        .send_call(
            "preview_register",
            Some(registration(&f, "completed once", port)),
        )
        .await;
    timeout(Duration::from_secs(2), gate.ready.notified())
        .await
        .unwrap();
    let recorded = witness.call("preview_list", Some(params(&f))).await["result"].clone();
    assert_eq!(recorded["apps"].as_array().unwrap().len(), 1);
    assert_eq!(recorded["apps"][0]["name"], "completed once");
    logout(&f, &original_cookie).await;
    gate.resume.notify_one();
    original.closed_without_reply(id).await;
    assert_eq!(
        witness.call("preview_list", Some(params(&f))).await["result"],
        recorded
    );
    witness.close().await;
    f.finish().await;
}
