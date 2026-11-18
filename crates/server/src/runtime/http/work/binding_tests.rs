use super::binding_storage::{assign_project, report, target_project};
use super::*;
use std::path::Path;

const PATH: &str = "/api/v1/work/binding";

fn post(f: &AgentHttpFixture, route: &str) -> reqwest::RequestBuilder {
    f.client
        .post(format!("{}{route}", f.server.url()))
        .header("cookie", &f.cookie)
}

fn request(f: &AgentHttpFixture, action: &str) -> Value {
    json!({"action":action, "workspace_id":f.workspace, "pane_id":f.pane, "run_id":f.run})
}

async fn query(f: &AgentHttpFixture, request: &Value, status: StatusCode) -> Value {
    let response = post(f, PATH).json(request).send().await.unwrap();
    assert_eq!(response.status(), status);
    assert_eq!(response.headers()["Cache-Control"], "no-store");
    let bytes = response.bytes().await.unwrap();
    assert!(bytes.len() <= sodashitsu_protocol::work_binding::HTTP_BYTES);
    serde_json::from_slice(&bytes).unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn actual_http_work_binding_accepts_current_cookie_scope_and_expected_revision() {
    let f = AgentHttpFixture::new().await;
    let (target, project) = target_project(&f).await;
    let read = request(&f, "read");
    let unauthenticated = f
        .client
        .post(format!("{}{PATH}", f.server.url()))
        .json(&read)
        .send()
        .await
        .unwrap();
    assert_eq!(unauthenticated.status(), StatusCode::UNAUTHORIZED);
    let no_json = post(&f, PATH).body("{}").send().await.unwrap();
    assert_eq!(no_json.status(), StatusCode::BAD_REQUEST);
    let mut wrong_workspace = read.clone();
    wrong_workspace["workspace_id"] = json!(target);
    query(&f, &wrong_workspace, StatusCode::NOT_FOUND).await;
    let mut wrong_run = read.clone();
    wrong_run["run_id"] = json!(sodashitsu_domain::new_id().unwrap());
    query(&f, &wrong_run, StatusCode::CONFLICT).await;
    let mut forged = read.clone();
    forged["session_id"] = json!(A_SESSION);
    query(&f, &forged, StatusCode::BAD_REQUEST).await;
    let mut too_long = serde_json::to_vec(&read).unwrap();
    too_long.resize(sodashitsu_protocol::work_binding::HTTP_BYTES + 1, b' ');
    let large = post(&f, PATH)
        .header("content-type", "application/json")
        .body(too_long)
        .send()
        .await
        .unwrap();
    assert_eq!(large.status(), StatusCode::PAYLOAD_TOO_LARGE);

    let base = json!({"version":1, "workspace_id":f.workspace, "pane_id":f.pane,
                       "run_id":f.run, "status":"unbound", "revision":null});
    assert_eq!(query(&f, &read, StatusCode::OK).await, base);
    let mut set = request(&f, "set");
    set["target_workspace_id"] = json!(target);
    set["expected_revision"] = Value::Null;
    query(&f, &set, StatusCode::CONFLICT).await;
    report(&f, start(Engine::Claude, A_SESSION)).await;
    assign_project(&f, target, Some(Path::new("/proc")));
    assert_eq!(
        query(&f, &set, StatusCode::CONFLICT).await,
        json!({"error":{"code":"work_unsupported"}})
    );
    assign_project(&f, target, Some(&project));
    let bound = query(&f, &set, StatusCode::OK).await;
    let mut expected = base.clone();
    expected["status"] = json!("bound");
    expected["target_workspace_id"] = json!(target);
    expected["revision"] = bound["revision"].clone();
    assert!(
        sodashitsu_protocol::pane_invocation::parse_id(bound["revision"].as_str().unwrap())
            .is_some()
    );
    assert_eq!(bound, expected);
    assert_eq!(query(&f, &read, StatusCode::OK).await, expected);
    let encoded = serde_json::to_string(&bound).unwrap();
    assert!(!encoded.contains(A_SESSION) && !encoded.contains(project.to_str().unwrap()));
    assert_eq!(
        inspect(&f, f.target()).await["agent"]["session_id"],
        A_SESSION
    );
    query(&f, &set, StatusCode::CONFLICT).await;
    let mut stale = base.clone();
    stale["status"] = json!("stale");
    stale["revision"] = bound["revision"].clone();
    assign_project(&f, target, Some(Path::new("/proc")));
    assert_eq!(query(&f, &read, StatusCode::OK).await, stale);
    assign_project(&f, target, Some(&project));
    report(&f, start(Engine::Codex, B_SESSION)).await;
    assert_eq!(query(&f, &read, StatusCode::OK).await, stale);
    let mut clear = request(&f, "clear");
    clear["expected_revision"] = stale["revision"].clone();
    assert_eq!(query(&f, &clear, StatusCode::OK).await, base);
    assert_eq!(query(&f, &read, StatusCode::OK).await, base);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn actual_http_work_binding_preserves_unknown_effect_code_for_owned_commit() {
    let f = AgentHttpFixture::new().await;
    let (target, _) = target_project(&f).await;
    report(&f, start(Engine::Claude, A_SESSION)).await;
    let mut set = request(&f, "set");
    set["target_workspace_id"] = json!(target);
    set["expected_revision"] = Value::Null;
    let (entered, release) = f.server.shared.work_binding.pause_commit_for_test(true);
    let request = post(&f, PATH).json(&set);
    let submitted = tokio::spawn(async move { request.send().await.unwrap() });
    tokio::time::timeout(Duration::from_secs(2), entered)
        .await
        .unwrap()
        .unwrap();
    let response = submitted.await.unwrap();
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(response.headers()["cache-control"], "no-store");
    assert_eq!(
        response.json::<Value>().await.unwrap(),
        json!({"error":{"code":"work_binding_outcome_unknown"}})
    );
    release.send(()).unwrap();
    let read = query(&f, &self::request(&f, "read"), StatusCode::OK).await;
    assert_eq!(read["target_workspace_id"], json!(target));
    f.finish().await;
}
