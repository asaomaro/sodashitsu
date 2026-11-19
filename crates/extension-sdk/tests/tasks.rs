//! SDK stream contract only. Authority/Hub/real authors are integration tests.
use serde_json::{Value, json};
use sodashitsu_extension_sdk::{
    CallOptions, Client, ErrorKind, Options, Session,
    task::{
        Id, Kind, Kinds, OperatorEngine, OperatorRequest, OperatorRequestRef, OperatorState,
        Prepare, RelativePath, Status, Target, TaskRef,
    },
};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream, ReadHalf, WriteHalf};
use tokio::time::timeout;
const ID: &str = "9909396f-0463-4099-82af-95ac6815ec65";
const OTHER: &str = "9909396f-0463-4099-82af-95ac6815ec66";
const METHODS: [&str; 5] = [
    "task.kinds",
    "task.prepare",
    "task.start",
    "task.status",
    "task.cancel",
];
type Reader = BufReader<ReadHalf<DuplexStream>>;
type Writer = WriteHalf<DuplexStream>;
fn target() -> Target {
    Target::new(Id::parse(ID).unwrap(), Id::parse(OTHER).unwrap())
}
fn prepare() -> Prepare {
    Prepare::new(
        target(),
        Kind::Codex,
        RelativePath::parse("task.md").unwrap(),
    )
}
fn reference() -> TaskRef {
    TaskRef::new(Id::parse(ID).unwrap())
}
fn ready() -> Value {
    json!({"task_id":ID,"kind":"codex","task_file":"task.md","state":"ready","pane_id":null,"run_id":null,"error":null,"save_effect":"none","cleanup_incomplete":false,"cancel_allowed":true})
}
fn hello(methods: &[&str]) -> Value {
    json!({"type":"ext.hello","v":1,"runId":ID,"extension":{"id":"task-sdk","scope":"user"},"allow":["agent-start"],"onUnresponsive":"pass","methods":(["ext.features","ext.panes"].into_iter().chain(methods.iter().copied()).collect::<Vec<_>>()),"events":["ext.hello","ext.result","ext.error","ext.dropped","ext.panes"],"display":{"features":[],"scriptEnabled":false,"limits":{}},"limits":{"lineBytes":4194304,"requestsPerSec":50,"inputBytesPerSec":2097152,"outQueueLines":512,"displays":16,"displayBytes":8388608}})
}
async fn send(writer: &mut Writer, value: Value) {
    let mut bytes = serde_json::to_vec(&value).unwrap();
    bytes.push(b'\n');
    writer.write_all(&bytes).await.unwrap();
}
async fn request(reader: &mut Reader) -> Value {
    let mut line = String::new();
    assert!(
        timeout(Duration::from_secs(2), reader.read_line(&mut line))
            .await
            .unwrap()
            .unwrap()
            > 0
    );
    serde_json::from_str(&line).unwrap()
}
async fn connected(methods: &[&str]) -> (Session, Reader, Writer) {
    let (a, b) = tokio::io::duplex(65536);
    let (r, w) = tokio::io::split(a);
    let (pr, mut pw) = tokio::io::split(b);
    send(&mut pw, hello(methods)).await;
    let session = Session::connect(r, w, Options::default()).await.unwrap();
    (session, BufReader::new(pr), pw)
}
async fn reply(writer: &mut Writer, request: &Value, result: Value) {
    send(
        writer,
        json!({"type":"ext.result","id":request["id"],"ok":true,"result":result}),
    )
    .await;
}
async fn known(client: Client, method: &str) -> sodashitsu_extension_sdk::Result<Status> {
    match method {
        "task.start" => {
            client
                .task_start(&reference(), CallOptions::default())
                .await
        }
        "task.cancel" => {
            client
                .task_cancel(&reference(), CallOptions::default())
                .await
        }
        _ => {
            client
                .task_status(&reference(), CallOptions::default())
                .await
        }
    }
}

#[tokio::test]
async fn operator_requests_send_one_exact_message_and_validate_current_correlation() {
    let (session, mut reader, mut writer) = connected(&[
        "task.operator_request",
        "task.operator_status",
        "task.operator_cancel",
    ])
    .await;
    let client = session.client();
    let author = client.clone();
    let job = tokio::spawn(async move {
        let task = OperatorRequest::new(
            target(),
            OperatorEngine::Codex,
            RelativePath::parse("task.md").unwrap(),
        )
        .unwrap();
        author
            .task_operator_request(&task, CallOptions::default())
            .await
    });
    let create = request(&mut reader).await;
    assert_eq!(create["method"], "task.operator_request");
    assert_eq!(
        create["params"],
        json!({"pane_id":ID,"instance_id":OTHER,"kind":"codex","task_file":"task.md"})
    );
    let summary = json!({
        "request_id":ID,"workspace_id":OTHER,"pane_id":ID,"instance_id":OTHER,"kind":"codex",
        "task_file":"task.md","extension":"task-sdk","state":"pending","failure":null
    });
    reply(&mut writer, &create, summary.clone()).await;
    assert_eq!(job.await.unwrap().unwrap().state, OperatorState::Pending);
    for (method, matches) in [
        ("task.operator_status", true),
        ("task.operator_cancel", false),
    ] {
        let client = client.clone();
        let job = tokio::spawn(async move {
            let request = OperatorRequestRef {
                request_id: Id::parse(ID).unwrap(),
            };
            if matches {
                client
                    .task_operator_status(&request, CallOptions::default())
                    .await
            } else {
                client
                    .task_operator_cancel(&request, CallOptions::default())
                    .await
            }
        });
        let request = request(&mut reader).await;
        assert_eq!(request["method"], method);
        assert_eq!(request["params"], json!({"request_id":ID}));
        let mut status = summary.clone();
        if !matches {
            status["request_id"] = json!(OTHER);
        }
        reply(&mut writer, &request, status).await;
        let result = job.await.unwrap();
        if matches {
            assert_eq!(result.unwrap().state, OperatorState::Pending);
        } else {
            assert_eq!(result.unwrap_err().kind(), ErrorKind::Protocol);
        }
    }
}
#[tokio::test]
async fn five_helpers_send_exact_values_and_decode_current_results() {
    let (session, mut reader, mut writer) = connected(&METHODS).await;
    let client = session.client();
    let c = client.clone();
    let call = tokio::spawn(async move {
        c.task_kinds(
            &target(),
            CallOptions {
                timeout: Duration::from_secs(1),
            },
        )
        .await
    });
    let r = request(&mut reader).await;
    assert_eq!(r["method"], "task.kinds");
    assert_eq!(r["params"], serde_json::to_value(target()).unwrap());
    reply(
        &mut writer,
        &r,
        serde_json::to_value(Kinds::new([true, false, true, false, true])).unwrap(),
    )
    .await;
    assert!(!call.await.unwrap().unwrap().available(Kind::Codex));
    let c = client.clone();
    let call =
        tokio::spawn(async move { c.task_prepare(&prepare(), CallOptions::default()).await });
    let r = request(&mut reader).await;
    assert_eq!(r["method"], "task.prepare");
    assert_eq!(r["params"], serde_json::to_value(prepare()).unwrap());
    reply(&mut writer, &r, ready()).await;
    assert_eq!(
        call.await.unwrap().unwrap().task_id(),
        reference().task_id()
    );
    for method in ["task.start", "task.status", "task.cancel"] {
        let c = client.clone();
        let call = tokio::spawn(async move { known(c, method).await });
        let r = request(&mut reader).await;
        assert_eq!(r["method"], method);
        assert_eq!(r["params"], json!({"task_id":ID}));
        let mut v = ready();
        v["state"] = json!("queued");
        reply(&mut writer, &r, v.clone()).await;
        assert_eq!(
            serde_json::to_value(call.await.unwrap().unwrap()).unwrap(),
            v
        );
    }
    assert!(session.close().await.unwrap().transport_closed);
}
#[tokio::test]
async fn prepare_reply_must_match_requested_kind_and_path() {
    for (key, value) in [("kind", json!("claude")), ("task_file", json!("other.md"))] {
        let (session, mut reader, mut writer) = connected(&METHODS).await;
        let client = session.client();
        let call = tokio::spawn(async move {
            client
                .task_prepare(&prepare(), CallOptions::default())
                .await
        });
        let r = request(&mut reader).await;
        let mut v = ready();
        v[key] = value;
        reply(&mut writer, &r, v).await;
        let result = call.await.unwrap();
        session.close().await.unwrap();
        assert_eq!(result.unwrap_err().kind(), ErrorKind::Protocol);
    }
}
#[tokio::test]
async fn known_id_helpers_reject_another_task_even_with_valid_status() {
    for method in ["task.start", "task.status", "task.cancel"] {
        let (session, mut reader, mut writer) = connected(&METHODS).await;
        let client = session.client();
        let call = tokio::spawn(async move { known(client, method).await });
        let r = request(&mut reader).await;
        let mut v = ready();
        v["task_id"] = json!(OTHER);
        reply(&mut writer, &r, v).await;
        let result = call.await.unwrap();
        session.close().await.unwrap();
        assert_eq!(result.unwrap_err().kind(), ErrorKind::Protocol);
    }
}
#[tokio::test]
async fn task_result_is_strict_at_the_sdk_boundary() {
    for (key, value) in [
        ("extra", json!(true)),
        ("pane_id", json!("bad")),
        ("state", json!("started")),
        ("cancel_allowed", json!(false)),
        ("error", json!("task_result_unknown")),
        ("save_effect", json!("unknown")),
        ("task_file", json!("../private")),
    ] {
        let (session, mut reader, mut writer) = connected(&METHODS).await;
        let client = session.client();
        let call = tokio::spawn(async move { known(client, "task.status").await });
        let r = request(&mut reader).await;
        let mut v = ready();
        v[key] = value;
        reply(&mut writer, &r, v).await;
        let result = call.await.unwrap();
        session.close().await.unwrap();
        assert_eq!(result.unwrap_err().kind(), ErrorKind::Protocol);
    }
}
#[tokio::test]
async fn unadvertised_task_method_has_no_transport_request() {
    let (session, mut reader, _writer) = connected(&[]).await;
    let result = session
        .client()
        .task_start(&reference(), CallOptions::default())
        .await;
    let mut line = String::new();
    let no_request = timeout(Duration::from_millis(30), reader.read_line(&mut line))
        .await
        .is_err();
    session.close().await.unwrap();
    assert_eq!(result.unwrap_err().kind(), ErrorKind::Unsupported);
    assert!(no_request);
}
#[tokio::test]
async fn accepted_escaped_path_uses_larger_status_budget_and_oversize_request_is_unsent() {
    let mut accepted = None;
    for n in 2600..2800 {
        let path = vec!["\u{1}"; n]
            .chunks(200)
            .map(|p| p.concat())
            .collect::<Vec<_>>()
            .join("/");
        let p = Prepare::new(target(), Kind::Codex, RelativePath::parse(&path).unwrap());
        if Prepare::from_value(serde_json::to_value(&p).unwrap()).is_err() {
            break;
        }
        accepted = Some(p);
    }
    let p = accepted.unwrap();
    let (session, mut reader, mut writer) = connected(&METHODS).await;
    let client = session.client();
    let expected = p.task_file().as_str().to_owned();
    let call = tokio::spawn(async move { client.task_prepare(&p, CallOptions::default()).await });
    let r = request(&mut reader).await;
    let mut v = ready();
    v["task_file"] = json!(expected);
    assert!(serde_json::to_vec(&v).unwrap().len() > 16384);
    reply(&mut writer, &r, v).await;
    assert_eq!(call.await.unwrap().unwrap().task_file().as_str(), expected);
    let bad = Prepare::new(
        target(),
        Kind::Codex,
        RelativePath::parse(
            &vec!["\u{1}"; 3000]
                .chunks(200)
                .map(|p| p.concat())
                .collect::<Vec<_>>()
                .join("/"),
        )
        .unwrap(),
    );
    let result = session
        .client()
        .task_prepare(&bad, CallOptions::default())
        .await;
    let mut line = String::new();
    let no_request = timeout(Duration::from_millis(30), reader.read_line(&mut line))
        .await
        .is_err();
    session.close().await.unwrap();
    assert_eq!(result.unwrap_err().kind(), ErrorKind::InvalidInput);
    assert!(no_request);
}
#[tokio::test]
async fn sent_start_timeout_is_unknown_and_never_automatically_retried() {
    let (session, mut reader, mut writer) = connected(&METHODS).await;
    let client = session.client();
    let call = tokio::spawn(async move {
        client
            .task_start(
                &reference(),
                CallOptions {
                    timeout: Duration::from_millis(40),
                },
            )
            .await
    });
    let r = request(&mut reader).await;
    assert_eq!(r["method"], "task.start");
    let result = call.await.unwrap();
    let mut line = String::new();
    let no_retry = timeout(Duration::from_millis(70), reader.read_line(&mut line))
        .await
        .is_err();
    let mut v = ready();
    v["state"] = json!("queued");
    reply(&mut writer, &r, v).await;
    session.close().await.unwrap();
    assert_eq!(result.unwrap_err().kind(), ErrorKind::OutcomeUnknown);
    assert!(no_retry);
}
#[tokio::test]
async fn current_business_error_preserves_code_without_retry_or_diagnostic_text() {
    let (session, mut reader, mut writer) = connected(&METHODS).await;
    let client = session.client();
    let call = tokio::spawn(async move { known(client, "task.status").await });
    let r = request(&mut reader).await;
    send(&mut writer,json!({"type":"ext.result","id":r["id"],"ok":false,"error":{"code":"task_not_found","message":"PRIVATE_TASK_DETAIL"}})).await;
    let error = call.await.unwrap().unwrap_err();
    let mut line = String::new();
    let no_retry = timeout(Duration::from_millis(30), reader.read_line(&mut line))
        .await
        .is_err();
    session.close().await.unwrap();
    assert_eq!(error.kind(), ErrorKind::Business);
    assert_eq!(error.service().unwrap().code(), "task_not_found");
    assert!(!format!("{error:?} {error}").contains("PRIVATE_TASK_DETAIL"));
    assert!(no_retry);
}

#[tokio::test]
async fn kinds_helper_rejects_changed_order_flags_and_shape() {
    for patch in 0..4 {
        let (session, mut reader, mut writer) = connected(&METHODS).await;
        let client = session.client();
        let call =
            tokio::spawn(async move { client.task_kinds(&target(), CallOptions::default()).await });
        let r = request(&mut reader).await;
        let mut v = serde_json::to_value(Kinds::new([true; 5])).unwrap();
        match patch {
            0 => {
                v["kinds"].as_array_mut().unwrap().swap(0, 1);
            }
            1 => {
                v["kinds"][0]["available"] = json!(1);
            }
            2 => {
                v["kinds"][0]["path"] = json!("private executable");
            }
            _ => {
                v = Value::Null;
            }
        }
        reply(&mut writer, &r, v).await;
        let result = call.await.unwrap();
        session.close().await.unwrap();
        assert_eq!(result.unwrap_err().kind(), ErrorKind::Protocol);
    }
}

#[tokio::test]
async fn operator_prompt_helpers_correlate_the_exact_receipt() {
    use sodashitsu_extension_sdk::task::{OperatorPrompt, OperatorPromptRef};
    const CREATE: &str = "task.operator_prompt";
    const STATUS: &str = "task.operator_prompt_status";
    let (session, mut reader, mut writer) = connected(&[CREATE, STATUS]).await;
    let id = Id::parse(ID).unwrap();
    let instruction = Id::parse(OTHER).unwrap();
    let receipt = json!({"request_id": ID, "instruction_id": OTHER,
                         "task_file": "more.md", "state": "queued"});
    let prompt =
        OperatorPrompt::new(target(), id, RelativePath::parse("more.md").unwrap()).unwrap();
    let client = session.client();
    let create = tokio::spawn(async move {
        client
            .task_operator_prompt(&prompt, CallOptions::default())
            .await
    });
    let wire = request(&mut reader).await;
    assert_eq!(wire["method"], CREATE);
    assert_eq!(
        wire["params"],
        json!({"pane_id": ID, "instance_id": OTHER,
                                     "request_id": ID, "task_file": "more.md"})
    );
    reply(&mut writer, &wire, receipt.clone()).await;
    assert_eq!(create.await.unwrap().unwrap().to_value(), receipt);
    for (field, value) in [("instruction_id", json!(ID)), ("claim", json!("private"))] {
        let client = session.client();
        let lookup = tokio::spawn(async move {
            let reference = OperatorPromptRef {
                target: target(),
                request_id: id,
                instruction_id: instruction,
            };
            client
                .task_operator_prompt_status(&reference, CallOptions::default())
                .await
        });
        let wire = request(&mut reader).await;
        assert_eq!(wire["method"], STATUS);
        assert_eq!(
            wire["params"],
            json!({"pane_id": ID, "instance_id": OTHER,
                                         "request_id": ID, "instruction_id": OTHER})
        );
        let mut wrong = receipt.clone();
        wrong[field] = value;
        reply(&mut writer, &wire, wrong).await;
        assert_eq!(
            lookup.await.unwrap().unwrap_err().kind(),
            ErrorKind::Protocol
        );
    }
    session.close().await.unwrap();
}
