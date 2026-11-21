use super::*;
use sodashitsu_domain::{Snapshot, Workspace};
use std::time::Duration;
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream},
    time::timeout,
};

const WORKSPACE: &str = "11111111-1111-4111-8111-111111111111";
const PANE: &str = "22222222-2222-4222-8222-222222222222";
const RUN: &str = "33333333-3333-4333-8333-333333333333";
const SESSION: &str = "44444444-4444-4444-8444-444444444444";
const SELECTED_SCOPE: &str = "55555555-5555-4555-8555-555555555555";
const CONNECTION: &str = "66666666-6666-4666-8666-666666666666";
const PEER: &str = "77777777-7777-4777-8777-777777777777";

#[test]
fn source_report_must_belong_to_the_requested_run_and_identify_a_transferable_record() {
    let scope = Source {
        workspace: parse_id(WORKSPACE).unwrap(),
        pane: parse_id(PANE).unwrap(),
        run: parse_id(RUN).unwrap(),
    };
    let value = json!({"version":1, "workspace_id":WORKSPACE, "pane_id":PANE, "run_id":RUN,
        "status":"reported","agent":{"engine":"codex","session_id":SESSION,"source":"startup"}});
    let report = scope.decode(value.to_string().as_bytes()).unwrap();
    assert_eq!(report.engine, Engine::Codex);
    assert_eq!(report.session_id, parse_id(SESSION).unwrap());
    for (field, other) in [
        ("workspace_id", json!(RUN)),
        ("pane_id", json!(RUN)),
        ("run_id", json!(PANE)),
        ("status", json!("ended")),
        ("agent", serde_json::Value::Null),
    ] {
        let mut changed = value.clone();
        changed[field] = other;
        assert_eq!(
            scope
                .decode(changed.to_string().as_bytes())
                .err()
                .unwrap()
                .name,
            "HandoffSourceChanged"
        );
    }
    let mut without_id = value;
    without_id["agent"]["session_id"] = json!("currently-visible-but-untransferable");
    assert_eq!(
        scope
            .decode(without_id.to_string().as_bytes())
            .err()
            .unwrap()
            .name,
        "HandoffSourceUnsupported"
    );
}

#[test]
fn selected_machine_state_requires_the_requested_workspace_with_a_configured_project() {
    let folder = "/tmp/current work/checkout/../project";
    let mut target = Workspace::single("/tmp".into(), "/bin/bash".into()).unwrap();
    target.project_dir = Some(folder.into());
    let active = Workspace::single("/tmp/fallback".into(), "/bin/bash".into()).unwrap();
    let requested = target.id;
    let unconfigured = active.id;
    let mut snapshot = Snapshot::empty(0);
    snapshot.workspaces = vec![active, target];
    let state = SessionDocument::new(snapshot).unwrap().to_json().unwrap();
    assert_eq!(project_folder(&state, requested).unwrap(), folder);
    assert!(project_folder(&state, unconfigured).is_err());
    assert!(project_folder(&state, parse_id(WORKSPACE).unwrap()).is_err());

    let mut data: serde_json::Value = serde_json::from_slice(&state).unwrap();
    data["snapshot"]["workspaces"][0]["id"] = json!(requested);
    assert!(project_folder(data.to_string().as_bytes(), requested).is_err());
}

pub(in crate::handoff) async fn exchange(
    listener: &TcpListener,
) -> (String, Vec<String>, Vec<u8>, TcpStream) {
    let (stream, _) = listener.accept().await.unwrap();
    let mut reader = BufReader::new(stream);
    let mut request = String::new();
    reader.read_line(&mut request).await.unwrap();
    let mut headers = Vec::new();
    let mut length = 0;
    loop {
        let mut line = String::new();
        let read = reader.read_line(&mut line).await.unwrap();
        assert!(read > 0 && read <= 512);
        if line == "\r\n" {
            break;
        }
        let lower = line.trim().to_ascii_lowercase();
        if let Some(value) = lower.strip_prefix("content-length: ") {
            length = value.parse().unwrap();
        }
        headers.push(lower);
        assert!(headers.len() <= 24);
    }
    assert!(length <= 4096);
    let mut body = vec![0; length];
    reader.read_exact(&mut body).await.unwrap();
    (
        request.trim().to_owned(),
        headers,
        body,
        reader.into_inner(),
    )
}

pub(in crate::handoff) async fn respond(
    mut socket: TcpStream,
    status: &str,
    body: serde_json::Value,
) {
    let body = body.to_string();
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    socket.write_all(response.as_bytes()).await.unwrap();
}

#[tokio::test]
async fn selected_state_uses_the_original_scope_once_even_if_its_generation_ends() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = reqwest::Url::parse(&format!("http://{}/", listener.local_addr().unwrap())).unwrap();
    let server = Server::fixture(super::super::fixture_http().await.clone(), url);
    let peer = tokio::spawn(async move {
        let (method, headers, _, stream) = exchange(&listener).await;
        assert_eq!(method, "GET /api/v1/machines HTTP/1.1");
        assert!(
            headers
                .iter()
                .any(|line| line == "cookie: soda_rust_session=fixture")
        );
        respond(stream, "200 OK", json!({
            "runtime_id":RUN,"revision":SESSION,"machines":[{
                "id":WORKSPACE,"label":"target","target":"fixture","remote_state_dir":"/state",
                "enabled":true,"profile_generation":PANE,"status":"online",
                "peer_instance_id":PEER,"connection_id":CONNECTION,"error":null,"last_response_ms":null
            }]
        })).await;
        let (method, _, body, stream) = exchange(&listener).await;
        assert_eq!(method, "POST /api/v1/machines/open HTTP/1.1");
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&body).unwrap(),
            json!({"machine_id":WORKSPACE,"expected_generation":PANE})
        );
        respond(stream, "200 OK", json!({
                "scope_id":SELECTED_SCOPE,"runtime_id":RUN,"machine_id":WORKSPACE,"profile_generation":PANE,
                "peer_instance_id":PEER,"connection_id":CONNECTION,"capabilities":[]
        })).await;
        let (method, headers, _, stream) = exchange(&listener).await;
        assert_eq!(
            method,
            format!("GET /api/v1/machine-channels/{SELECTED_SCOPE}/api/v1/state HTTP/1.1")
        );
        assert!(
            headers
                .iter()
                .any(|line| line == &format!("soda-machine-connection-id: {CONNECTION}"))
        );
        respond(
            stream,
            "409 Conflict",
            json!({"error":{"code":"machine_changed"}}),
        )
        .await;
        assert!(
            timeout(Duration::from_millis(80), listener.accept())
                .await
                .is_err()
        );
    });
    let result = Target::select(
        &server,
        parse_id(WORKSPACE).unwrap(),
        parse_id(PANE).unwrap(),
    )
    .await;
    assert_eq!(result.err().unwrap().name, "MachineChanged");
    timeout(Duration::from_secs(3), peer)
        .await
        .unwrap()
        .unwrap();
}
