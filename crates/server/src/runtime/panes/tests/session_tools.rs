use super::{pane_question_ws::Socket, *};
use std::time::Duration;

async fn report(f: &AgentHttpFixture, session: &str) {
    let (address, mut invocation) = child_scope(&f.server, &f.secret(), f.pane).await;
    invocation.operation = start(Engine::Claude, session);
    assert_eq!(
        invoke(&address, &invocation).await,
        Reply::ReportAccepted(invocation.target)
    );
}
fn location(f: &AgentHttpFixture) -> Value {
    json!({"workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run})
}
fn fields(title: &str) -> Value {
    json!({"title":title,"body":"line one\nline two","tags":["work"],"group":""})
}
async fn notes(socket: &mut Socket, f: &AgentHttpFixture) -> Value {
    socket.call("agent_session_notes", Some(location(f))).await["result"].clone()
}
fn save(f: &AgentHttpFixture, source: &Value, title: &str, previous: Option<Value>) -> Value {
    let mut p = location(f);
    p["source"] = source.clone();
    p["fields"] = fields(title);
    if let Some(previous) = previous {
        p["previous"] = previous;
    }
    p
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cas_and_report_aba_keep_the_current_document() {
    let f = AgentHttpFixture::new().await;
    report(&f, A_SESSION).await;
    let mut socket = Socket::open(&f, &f.cookie).await;
    let source = notes(&mut socket, &f).await["source"].clone();
    let first = socket
        .call(
            "agent_session_note_save",
            Some(save(&f, &source, "first", None)),
        )
        .await;
    let id = first["result"]["saved_id"].clone();
    let previous = json!({"id":id,"revision":1});
    let update = socket
        .call(
            "agent_session_note_save",
            Some(save(&f, &source, "second", Some(previous.clone()))),
        )
        .await;
    assert_eq!(update["result"]["notes"][0]["revision"], 2);
    let conflict = socket
        .call(
            "agent_session_note_save",
            Some(save(&f, &source, "stale", Some(previous))),
        )
        .await;
    assert_eq!(conflict["error"]["code"], "session_note_conflict");
    report(&f, B_SESSION).await;
    report(&f, A_SESSION).await;
    let stale = socket
        .call(
            "agent_session_note_save",
            Some(save(&f, &source, "old report", None)),
        )
        .await;
    assert_eq!(stale["error"]["code"], "agent_changed");
    let current = notes(&mut socket, &f).await;
    assert_eq!(current["notes"].as_array().unwrap().len(), 1);
    assert_eq!(current["notes"][0]["title"], "second");
    socket.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn accepted_change_survives_socket_drop_and_commit_revocation_rejects() {
    let f = AgentHttpFixture::new().await;
    report(&f, A_SESSION).await;
    let mut socket = Socket::open(&f, &f.cookie).await;
    let source = notes(&mut socket, &f).await["source"].clone();
    let (entered, release) = f.server.shared.session_tools.pause_before_commit();
    socket
        .send_call(
            "agent_session_note_save",
            Some(save(&f, &source, "survives", None)),
        )
        .await;
    tokio::time::timeout(Duration::from_secs(3), entered)
        .await
        .unwrap()
        .unwrap();
    socket.close().await;
    release.send(()).unwrap();
    let mut reader = Socket::open(&f, &f.cookie).await;
    let saved = tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            let result = notes(&mut reader, &f).await;
            if result["notes"].as_array().is_some_and(|v| !v.is_empty()) {
                break result;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    assert_eq!(saved["notes"][0]["title"], "survives");
    let (entered, release) = f.server.shared.session_tools.pause_before_commit();
    let pending = reader
        .send_call(
            "agent_session_note_save",
            Some(save(&f, &source, "revoked", None)),
        )
        .await;
    tokio::time::timeout(Duration::from_secs(3), entered)
        .await
        .unwrap()
        .unwrap();
    report(&f, B_SESSION).await;
    release.send(()).unwrap();
    assert_eq!(
        reader.reply(pending).await["error"]["code"],
        "agent_changed"
    );
    report(&f, A_SESSION).await;
    assert_eq!(
        notes(&mut reader, &f).await["notes"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    reader.close().await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn post_replace_failure_is_unknown_and_visible_on_reread() {
    let f = AgentHttpFixture::new().await;
    report(&f, A_SESSION).await;
    let mut socket = Socket::open(&f, &f.cookie).await;
    let source = notes(&mut socket, &f).await["source"].clone();
    f.server.shared.session_tools.fail_after_replace();
    let reply = socket
        .call(
            "agent_session_note_save",
            Some(save(&f, &source, "saved", None)),
        )
        .await;
    assert_eq!(reply["error"]["code"], "outcome_unknown");
    assert_eq!(notes(&mut socket, &f).await["notes"][0]["title"], "saved");
    socket.close().await;
    f.finish().await;
}
