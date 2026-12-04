#![cfg(target_os = "linux")]

use serde_json::{Value, json};
use sodashitsu_protocol::pane_invocation::{Request, socket_name};
use std::io::{Read, Write};
use std::{
    os::linux::net::SocketAddrExt,
    os::unix::net::{SocketAddr, UnixListener},
    process::{Command, Output, Stdio},
    thread,
};

const P: &str = "22222222-2222-4222-8222-222222222222";
const R: &str = "33333333-3333-4333-8333-333333333333";
fn dto() -> Value {
    json!({"source":{"kind":"claude","session_id":"session-1","report_revision":"44444444-4444-4444-8444-444444444444"},"state":"unavailable","partial":true,"items":[],"reason":"limited"})
}
fn run(reply: Vec<u8>, operation: &str) -> Output {
    let name = socket_name(sodashitsu_domain::new_id().unwrap());
    let listener =
        UnixListener::bind_addr(&SocketAddr::from_abstract_name(&name).unwrap()).unwrap();
    let responder = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut bytes = Vec::new();
        loop {
            let mut b = [0];
            stream.read_exact(&mut b).unwrap();
            bytes.push(b[0]);
            if b[0] == b'\n' {
                break;
            }
        }
        let request = Request::parse(&bytes).unwrap();
        assert!(matches!(
            request.operation,
            sodashitsu_protocol::pane_invocation::Operation::AgentSessionTodos
        ));
        stream.write_all(&reply).unwrap();
    });
    let output = Command::new(env!("CARGO_BIN_EXE_sodactl"))
        .env_clear()
        .env("SODA_PANE_SOCKET", name)
        .env("SODA_PANE_ID", P)
        .env("SODA_PANE_RUN_ID", R)
        .env("SODA_PANE_CAPABILITY", "aa".repeat(32))
        .args(["agent", operation])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    responder.join().unwrap();
    output
}
#[test]
fn current_pane_checks_complete_reply_and_refusals() {
    let good = format!(
        "{}\n",
        json!({"version":1,"result":{"pane_id":P,"run_id":R,"data":dto()}})
    );
    let out = run(good.clone().into_bytes(), "todos");
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(serde_json::from_slice::<Value>(&out.stdout).unwrap(), dto());
    for reply in [
        good.replace(R, P),
        good.trim_end().to_owned(),
        format!("{good}{{}}\n"),
        "{\"version\":1,\"error\":{\"code\":\"stale_pane\"}}\n".into(),
    ] {
        let out = run(reply.into_bytes(), "todos");
        assert_eq!(out.status.code(), Some(1));
        assert!(out.stdout.is_empty());
    }
    let out = run(
        b"{\"version\":1,\"error\":{\"code\":\"unauthorized\"}}\n".to_vec(),
        "todos",
    );
    assert_eq!(out.status.code(), Some(3));
    assert!(out.stdout.is_empty());
}
#[test]
fn grammar_rejects_options_without_an_explicit_target() {
    for args in [
        vec!["agent", "notes", "--url", "http://127.0.0.1:1"],
        vec!["agent", "todos", "@name", "--url", "http://127.0.0.1:1"],
        vec!["agent", "notes", "abc"],
        vec!["agent", "notes", "1234"],
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_sodactl"))
            .env_clear()
            .args(args)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(2));
        assert!(out.stdout.is_empty());
    }
}

#[tokio::test]
async fn explicit_target_uses_authenticated_management_and_validates_data() {
    use futures_util::{SinkExt, StreamExt};
    use tokio::{
        net::TcpListener,
        time::{Duration, timeout},
    };
    use tokio_tungstenite::{
        accept_hdr_async,
        tungstenite::{
            Message,
            handshake::server::{Request as WsRequest, Response},
        },
    };
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let mut socket = accept_hdr_async(stream, |req: &WsRequest, mut response: Response| {
            assert_eq!(
                req.headers()["cookie"],
                format!("soda_rust_session={}", "A".repeat(43))
            );
            response.headers_mut().insert(
                "sec-websocket-protocol",
                sodashitsu_management_client::PROTOCOL.parse().unwrap(),
            );
            Ok(response)
        })
        .await
        .unwrap();
        socket
            .send(Message::Text(
                json!({"event":"welcome","connection_id":"88888888-8888-4888-8888-888888888888"})
                    .to_string()
                    .into(),
            ))
            .await
            .unwrap();
        let request: Value =
            serde_json::from_str(&socket.next().await.unwrap().unwrap().into_text().unwrap())
                .unwrap();
        assert_eq!(request["method"], "graph_read");
        let projection = json!({"workspaces":[{"workspace_id":"55555555-5555-4555-8555-555555555555","label":"w","group_id":null,"tabs":[{"tab_id":"66666666-6666-4666-8666-666666666666","label":"t","panes":[{"pane_id":P,"label":null,"kind":"terminal","run_id":R,"agent":null,"subagents":null}]}]}]});
        socket
            .send(Message::Text(
                json!({"id":request["id"],"result":projection})
                    .to_string()
                    .into(),
            ))
            .await
            .unwrap();
        let request: Value =
            serde_json::from_str(&socket.next().await.unwrap().unwrap().into_text().unwrap())
                .unwrap();
        assert_eq!(request["method"], "agent_session_todos");
        assert_eq!(
            request["params"],
            json!({"workspace_id":"55555555-5555-4555-8555-555555555555","pane_id":P,"run_id":R})
        );
        socket
            .send(Message::Text(
                json!({"id":request["id"],"result":dto()})
                    .to_string()
                    .into(),
            ))
            .await
            .unwrap();
    });
    let child = tokio::task::spawn_blocking(move || {
        Command::new(env!("CARGO_BIN_EXE_sodactl"))
            .env_clear()
            .env("SODA_SESSION", "A".repeat(43))
            .args(["agent", "todos", "2222", "--url", &url])
            .output()
            .unwrap()
    });
    let out = timeout(Duration::from_secs(8), child)
        .await
        .unwrap()
        .unwrap();
    server.await.unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(serde_json::from_slice::<Value>(&out.stdout).unwrap(), dto());
}
