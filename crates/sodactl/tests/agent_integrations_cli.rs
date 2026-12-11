use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::{process::Command, time::Duration};
use tokio::{net::TcpListener, time::timeout};
use tokio_tungstenite::{
    accept_hdr_async,
    tungstenite::{
        Message,
        handshake::server::{Request, Response},
    },
};

const WAIT: Duration = Duration::from_secs(5);
async fn exercise(result: Value, json_output: bool, expected: i32) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let peer = tokio::spawn(async move {
        let (tcp, _) = timeout(WAIT, listener.accept()).await.unwrap().unwrap();
        let mut ws = accept_hdr_async(tcp, |req: &Request, mut response: Response| {
            assert_eq!(req.uri().path(), "/api/v1/ws");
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
        ws.send(Message::Text(
            json!({"event":"welcome","connection_id":"11111111-1111-4111-8111-111111111111"})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
        let request: Value = serde_json::from_str(
            &timeout(WAIT, ws.next())
                .await
                .unwrap()
                .unwrap()
                .unwrap()
                .into_text()
                .unwrap(),
        )
        .unwrap();
        assert_eq!(request["method"], "agent_integrations_status");
        assert_eq!(request["params"], json!({}));
        ws.send(Message::Text(
            json!({"id":request["id"],"result":result})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
        assert!(
            timeout(WAIT, ws.next())
                .await
                .unwrap()
                .is_none_or(|v| v.is_err() || v.unwrap().is_close())
        );
    });
    let output = tokio::task::spawn_blocking(move || {
        let mut command = Command::new(env!("CARGO_BIN_EXE_sodactl"));
        command
            .args(["agent", "integrations", "--url", &url])
            .env("SODA_SESSION", "A".repeat(43));
        if json_output {
            command.arg("--json");
        }
        command.output().unwrap()
    })
    .await
    .unwrap();
    peer.await.unwrap();
    assert_eq!(output.status.code(), Some(expected));
    if expected != 0 {
        assert!(output.stdout.is_empty());
    }
    String::from_utf8(output.stdout).unwrap()
}
fn status() -> Value {
    json!({"agents":{"claude":{"cli":"detected","hook":"installed"},"codex":{"cli":"not_detected","hook":"needs_update"},"copilot":{"cli":"unknown","hook":"not_installed"},"agy":{"cli":"detected","hook":"installed"},"muse":{"cli":"unknown","hook":"not_installed"},"grok":{"cli":"detected","hook":"installed"},"cursor":{"cli":"not_detected","hook":"not_installed"}},"status_line":"none"})
}
#[tokio::test]
async fn status_table_and_json() {
    let output = exercise(status(), false, 0).await;
    assert_eq!(
        output,
        "kind\t実行ファイル\tフック\nclaude\tあり\t導入済み\ncodex\tなし\t更新が必要\ncopilot\t不明\t未導入\nagy\tあり\t導入済み\nmuse\t不明\t未導入\ngrok\tあり\t導入済み\ncursor\tなし\t未導入\n"
    );
    let output = exercise(status(), true, 0).await;
    assert_eq!(serde_json::from_str::<Value>(&output).unwrap(), status());
}
#[tokio::test]
async fn malformed_status_is_not_a_result() {
    let mut bad = status();
    bad["agents"]["claude"]["hook"] = json!("unexpected");
    exercise(bad, true, 1).await;
    let mut bad = status();
    bad["agents"].as_object_mut().unwrap().remove("codex");
    exercise(bad, false, 1).await;
    let mut bad = status();
    bad["extra"] = json!(true);
    exercise(bad, true, 1).await;
}
