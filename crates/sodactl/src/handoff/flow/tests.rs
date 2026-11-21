use super::*;
use crate::handoff::{
    fixture_http,
    socket::tests::{pair, welcome},
    target::tests::{exchange, respond},
};
use futures_util::{SinkExt, StreamExt};
use sodashitsu_protocol::{agent_report::Engine, agent_transfer::archive_directory};
use std::ffi::OsString;
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::{WebSocketStream, tungstenite::Message};

const ID: &str = "11111111-1111-4111-8111-111111111111";
const ALTERNATE: &str = "22222222-2222-4222-8222-222222222222";

#[test]
fn cli_distinguishes_early_input_and_the_current_endpoint_arguments() {
    let args: Vec<OsString> = [
        "--url",
        "http://127.0.0.1:8080",
        "--workspace",
        ID,
        "--pane",
        ID,
        "--run",
        ID,
        "--machine",
        ID,
        "--target-workspace",
        ID,
    ]
    .into_iter()
    .map(OsString::from)
    .collect();
    let selected = Args::parse(&args).unwrap();
    assert_eq!(selected.source.pane.to_string(), ID);
    assert_eq!(selected.machine.to_string(), ID);
    assert!(Args::parse(&args[..args.len() - 2]).is_err());
    let mut duplicate = args.clone();
    duplicate.extend(["--run", ID].into_iter().map(OsString::from));
    assert!(Args::parse(&duplicate).is_err());
    let mut invalid = args;
    invalid[5] = OsString::from("unknown");
    assert_eq!(Args::parse(&invalid).err().unwrap().code, 2);
}

#[test]
fn publication_status_records_the_precise_failed_request_and_retains_the_receipt() {
    for (stage, code, archive, install, wire_error) in [
        (
            Stage::Source,
            CallError::Rejected("agent_changed".into()),
            "not_requested",
            "not_requested",
            "agent_changed",
        ),
        (
            Stage::Finish,
            CallError::Unsent,
            "not_requested",
            "not_requested",
            "not_sent",
        ),
        (
            Stage::Finish,
            CallError::Transport,
            "unknown",
            "not_requested",
            "transport_unknown",
        ),
        (
            Stage::Finish,
            CallError::Rejected("transfer_sync_unknown".into()),
            "sync_unknown",
            "not_requested",
            "transfer_sync_unknown",
        ),
        (
            Stage::Finish,
            CallError::Rejected("agent_changed".into()),
            "rejected",
            "not_requested",
            "agent_changed",
        ),
        (
            Stage::Install,
            CallError::Unsent,
            "confirmed",
            "not_requested",
            "not_sent",
        ),
        (
            Stage::Install,
            CallError::InvalidReply,
            "confirmed",
            "unknown",
            "transport_unknown",
        ),
        (
            Stage::Install,
            CallError::Rejected("transfer_result_unknown".into()),
            "confirmed",
            "unknown",
            "transfer_result_unknown",
        ),
        (
            Stage::Install,
            CallError::Rejected("transfer_sync_unknown".into()),
            "confirmed",
            "sync_unknown",
            "transfer_sync_unknown",
        ),
    ] {
        let fields = Map::from_iter([
            ("receipt_id".into(), json!(ID)),
            ("directory".into(), json!(".soda/fixture")),
        ]);
        let output = stage.issue(code).outcome(fields);
        assert_eq!(output.code, 1);
        assert_eq!(output.value["stage"], stage.name());
        assert_eq!(output.value["archive_status"], archive);
        assert_eq!(output.value["install_status"], install);
        assert_eq!(output.value["error"]["code"], wire_error);
        assert_eq!(output.value["receipt_id"], ID);
        assert_eq!(output.value["directory"], ".soda/fixture");
        assert!(output.value.get("native_path").is_none());
    }
}

async fn request(socket: &mut WebSocketStream<TcpStream>) -> Value {
    serde_json::from_str(&socket.next().await.unwrap().unwrap().into_text().unwrap()).unwrap()
}

async fn send(socket: &mut WebSocketStream<TcpStream>, frame: Value) {
    socket
        .send(Message::Text(frame.to_string().into()))
        .await
        .unwrap();
}

#[tokio::test]
async fn actual_flow_stops_before_finish_for_changed_source_and_before_install_on_b_refusal() {
    for changed in [true, false] {
        let (source_socket, source_join) = pair(true, welcome(), async |mut socket| {
            assert_eq!(request(&mut socket).await["method"], "work_export_read");
            send(
                &mut socket,
                json!({"id":1,"result":{"data":"YQ==","done":true}}),
            )
            .await;
        })
        .await;
        let (target_socket, target_join) = pair(true, welcome(), async move |mut socket| {
            let first = request(&mut socket).await;
            assert_eq!(first["method"], "work_import_chunk");
            assert_eq!(first["params"]["offset"], 0);
            send(&mut socket, json!({"id":1,"result":{"offset":1}})).await;
            if !changed {
                let second = request(&mut socket).await;
                assert_eq!(second["method"], "work_import_finish");
                send(
                    &mut socket,
                    json!({"id":2,"error":{"code":"agent_changed"}}),
                )
                .await;
            }
            let next = tokio::time::timeout(Duration::from_secs(2), socket.next())
                .await
                .unwrap();
            assert!(
                matches!(next, None | Some(Err(_)) | Some(Ok(Message::Close(_)))),
                "unexpected later request: {next:?}"
            );
        })
        .await;
        let report_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = reqwest::Url::parse(&format!(
            "http://{}/",
            report_listener.local_addr().unwrap()
        ))
        .unwrap();
        let server = Server::fixture(fixture_http().await.clone(), url);
        let reported = tokio::spawn(async move {
            let (method, _, body, tcp) = exchange(&report_listener).await;
            assert_eq!(method, "POST /api/v1/agents/reported HTTP/1.1");
            assert_eq!(
                serde_json::from_slice::<Value>(&body).unwrap(),
                json!({"workspace_id":ID,"pane_id":ID,"run_id":ID})
            );
            let session = if changed { ALTERNATE } else { ID };
            respond(tcp, "200 OK", json!({"version":1,"workspace_id":ID,"pane_id":ID,"run_id":ID,
                "status":"reported","agent":{"engine":"claude","session_id":session,"source":"startup"}})).await;
        });
        let id = sodashitsu_protocol::pane_invocation::parse_id(ID).unwrap();
        let source = Start {
            workspace_id: id,
            pane_id: id,
            run_id: id,
            engine: Engine::Claude,
            session_id: id,
        };
        let offer = ExportOffer::parse(
            json!({"id":ID,"meta":{"kind":"claude","session_id":ID,"source_pane_id":ID,"bytes":1,
                "sha256":"ca978112ca1bbdcafac231b39a23dc4da786eff8147c4e72b9807785afee48bb","memories":[],"warnings":[]}}),
            &source,
        ).unwrap();
        let receipt =
            UploadReceipt::parse(json!({"id":ID,"directory":archive_directory(id,id)}), id)
                .unwrap();
        let scope = serde_json::from_value(json!({
            "scope_id":ID,"runtime_id":ID,"machine_id":ID,"profile_generation":ID,
            "peer_instance_id":ID,"connection_id":ID,"capabilities":[]
        }))
        .unwrap();
        let flow = Flow {
            outgoing: source_socket.unwrap(),
            incoming: target_socket.unwrap(),
            offer,
            receipt,
            target: Target {
                machine: id,
                workspace: id,
                folder: "/project".into(),
                scope,
            },
            deadline: Instant::now() + Duration::from_secs(3),
        };
        let outcome = flow
            .complete(
                &server,
                Source {
                    workspace: id,
                    pane: id,
                    run: id,
                },
                &source,
            )
            .await;
        assert_eq!(outcome.code, 1);
        assert_eq!(
            outcome.value["stage"],
            if changed {
                "source_report"
            } else {
                "import_finish"
            }
        );
        assert_eq!(
            outcome.value["archive_status"],
            if changed { "not_requested" } else { "rejected" }
        );
        assert_eq!(outcome.value["install_status"], "not_requested");
        assert_eq!(outcome.value["receipt_id"], ID);
        source_join.await.unwrap();
        target_join.await.unwrap();
        reported.await.unwrap();
    }
}
