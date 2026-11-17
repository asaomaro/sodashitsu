use super::*;
use crate::runtime::{Config, Error, Server, ServerHandle};
use sodashitsu_domain::{SessionDocument, Snapshot, Workspace};
use std::{
    fs,
    os::unix::fs::{DirBuilderExt, PermissionsExt},
    path::PathBuf,
};

struct Fixture {
    root: PathBuf,
    config: Config,
    server: ServerHandle,
    client: reqwest::Client,
    cookie: String,
    token: Secret,
    workspace: uuid::Uuid,
}
impl Fixture {
    async fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "soda-work-http-{}",
            sodashitsu_domain::new_id().unwrap()
        ));
        fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
        let state = root.join("state");
        fs::DirBuilder::new().mode(0o700).create(&state).unwrap();
        let project = root.join("project");
        let skill = project.join(".agents/skills/example");
        fs::create_dir_all(&skill).unwrap();
        fs::create_dir(project.join(".git")).unwrap();
        fs::write(project.join("AGENTS.md"), "private project rule\n").unwrap();
        fs::write(
            skill.join("SKILL.md"),
            "---\nname: example\ndescription: private skill\n---\n日本語本文\n",
        )
        .unwrap();
        fs::write(skill.join("resource.txt"), "private resource\n").unwrap();
        fs::create_dir(root.join("home")).unwrap();
        let mut workspace =
            Workspace::single(project.to_str().unwrap().into(), "/bin/cat".into()).unwrap();
        workspace.project_dir = Some(project.to_str().unwrap().into());
        let id = workspace.id;
        let mut snapshot = Snapshot::empty(0);
        snapshot.workspaces.push(workspace);
        let file = state.join("session.json");
        fs::write(
            &file,
            SessionDocument::new(snapshot).unwrap().to_json().unwrap(),
        )
        .unwrap();
        fs::set_permissions(file, fs::Permissions::from_mode(0o600)).unwrap();
        let config = Config {
            state_dir: state,
            listen: "127.0.0.1:0".parse().unwrap(),
            tls: None,
        };
        let mut server = Server::start_with_work_sources(config.clone(), Self::sources(&root))
            .await
            .unwrap();
        let token = server.take_initial_token().unwrap();
        let _ = rustls::crypto::ring::default_provider().install_default();
        let client = reqwest::Client::builder()
            .no_proxy()
            .retry(reqwest::retry::never())
            .timeout(Duration::from_secs(6))
            .build()
            .unwrap();
        let response = client
            .post(format!("{}/api/v1/login", server.url()))
            .json(&json!({"token":token.expose()}))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let cookie = response.headers()["set-cookie"]
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_owned();
        Self {
            root,
            config,
            server,
            client,
            cookie,
            token,
            workspace: id,
        }
    }
    fn sources(root: &std::path::Path) -> core::TrustedSources {
        core::TrustedSources::new(
            Some(root.join("home")),
            Some(root.join("codex")),
            Some(root.join("claude")),
            Some(root.join("admin")),
        )
    }
    fn post(&self, path: &str) -> reqwest::RequestBuilder {
        self.client
            .post(format!("{}/api/v1/work/{path}", self.server.url()))
            .header("cookie", &self.cookie)
    }
    async fn inspect(&self) -> core::InspectReply {
        let response = self
            .post("inspect")
            .json(&json!({"workspace_id":self.workspace,"kind":"codex"}))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()["cache-control"], "no-store");
        core::InspectReply::parse(&response.bytes().await.unwrap()).unwrap()
    }
    fn read_request(c: &core::InspectReply) -> serde_json::Value {
        json!({"catalogue_id":c.catalogue_id(),"item_id":c.skills()[0].id(),"path":null})
    }
    async fn finish(self) {
        assert!(self.server.shutdown().await.unwrap().complete);
        fs::remove_dir_all(self.root).unwrap();
    }
}
async fn error(response: reqwest::Response, status: StatusCode, code: &str) {
    assert_eq!(response.status(), status);
    assert_eq!(response.headers()["cache-control"], "no-store");
    assert_eq!(
        response.json::<serde_json::Value>().await.unwrap(),
        json!({"error":{"code":code}})
    );
}
#[tokio::test]
async fn actual_session_inspects_and_reads_rule_skill_and_literal_resource() {
    let f = Fixture::new().await;
    let c = f.inspect().await;
    assert_eq!(c.skills().len(), 1);
    assert_eq!(c.rules().len(), 1);
    let request = Fixture::read_request(&c);
    let response = f.post("read").json(&request).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let read = core::ReadReply::parse(&response.bytes().await.unwrap()).unwrap();
    assert!(read.text().as_str().contains("日本語本文"));
    let mut resource = request.clone();
    resource["path"] = json!("resource.txt");
    let response = f.post("read").json(&resource).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let read = core::ReadReply::parse(&response.bytes().await.unwrap()).unwrap();
    assert_eq!(read.text().as_str(), "private resource\n");
    let response = f
        .post("read")
        .json(&json!({"catalogue_id":c.catalogue_id(),"item_id":c.rules()[0].id(),"path":null}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        core::ReadReply::parse(&response.bytes().await.unwrap())
            .unwrap()
            .text()
            .as_str(),
        "private project rule\n"
    );
    f.finish().await;
}
#[tokio::test]
async fn auth_precedes_unknown_routes_methods_and_large_invalid_bodies() {
    let f = Fixture::new().await;
    for path in [
        "/api/v1/work",
        "/api/v1/work/unknown",
        "/api/v1/work/inspect",
    ] {
        for method in [reqwest::Method::POST, reqwest::Method::GET] {
            let response = f
                .client
                .request(method, format!("{}{path}", f.server.url()))
                .body(vec![b'x'; core::limits::SMALL_BYTES + 1])
                .send()
                .await
                .unwrap();
            error(
                response,
                StatusCode::UNAUTHORIZED,
                "authentication_required",
            )
            .await;
        }
    }
    f.finish().await;
}
#[tokio::test]
async fn known_routes_require_post_and_unknown_authenticated_routes_are_fixed_not_found() {
    let f = Fixture::new().await;
    let response = f
        .client
        .get(format!("{}/api/v1/work/inspect", f.server.url()))
        .header("cookie", &f.cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(response.headers()["allow"], "POST");
    error(
        response,
        StatusCode::METHOD_NOT_ALLOWED,
        "method_not_allowed",
    )
    .await;
    error(
        f.post("unknown").body("invalid").send().await.unwrap(),
        StatusCode::NOT_FOUND,
        "work_not_found",
    )
    .await;
    f.finish().await;
}
#[tokio::test]
async fn strict_inspect_and_read_shapes_duplicates_types_and_content_type_are_rejected() {
    let f = Fixture::new().await;
    let id = f.workspace;
    for body in [
        format!(r#"{{"workspace_id":"{id}","kind":"codex","root":"/"}}"#),
        format!(r#"{{"workspace_id":"{id}","kind":"codex","kind":"claude"}}"#),
        format!(r#"{{"workspace_id":"{id}"}}"#),
        format!(r#"{{"workspace_id":"{id}","kind":"node"}}"#),
        "[]".into(),
        "null".into(),
    ] {
        error(
            f.post("inspect")
                .header("content-type", "application/json")
                .body(body)
                .send()
                .await
                .unwrap(),
            StatusCode::BAD_REQUEST,
            "work_invalid",
        )
        .await;
    }
    let c = f.inspect().await;
    let mut value = Fixture::read_request(&c);
    value.as_object_mut().unwrap().remove("path");
    error(
        f.post("read").json(&value).send().await.unwrap(),
        StatusCode::BAD_REQUEST,
        "work_invalid",
    )
    .await;
    let mut value = Fixture::read_request(&c);
    value["path"] = json!("../AGENTS.md");
    error(
        f.post("read").json(&value).send().await.unwrap(),
        StatusCode::BAD_REQUEST,
        "work_invalid",
    )
    .await;
    error(
        f.post("inspect")
            .header("content-type", "text/plain")
            .body(json!({"workspace_id":f.workspace,"kind":"codex"}).to_string())
            .send()
            .await
            .unwrap(),
        StatusCode::BAD_REQUEST,
        "work_invalid",
    )
    .await;
    f.finish().await;
}
#[tokio::test]
async fn finite_body_budget_and_host_origin_query_guards_are_applied() {
    let f = Fixture::new().await;
    error(
        f.post("inspect")
            .header("content-type", "application/json")
            .body(vec![b' '; core::limits::SMALL_BYTES + 1])
            .send()
            .await
            .unwrap(),
        StatusCode::PAYLOAD_TOO_LARGE,
        "input_limit",
    )
    .await;
    for response in [
        f.post("inspect")
            .header("host", "foreign.invalid")
            .json(&json!({}))
            .send()
            .await
            .unwrap(),
        f.post("inspect")
            .header("origin", "https://foreign.invalid")
            .json(&json!({}))
            .send()
            .await
            .unwrap(),
        f.post("inspect?secret=forbidden")
            .json(&json!({}))
            .send()
            .await
            .unwrap(),
    ] {
        error(response, StatusCode::FORBIDDEN, "origin_or_host_rejected").await;
    }
    f.finish().await;
}
#[tokio::test]
async fn actual_fs_changes_return_work_error_and_never_file_error_or_raw_paths() {
    let f = Fixture::new().await;
    let c = f.inspect().await;
    fs::write(
        f.root.join("project/.agents/skills/example/SKILL.md"),
        "changed",
    )
    .unwrap();
    error(
        f.post("read")
            .json(&Fixture::read_request(&c))
            .send()
            .await
            .unwrap(),
        StatusCode::CONFLICT,
        "work_changed",
    )
    .await;
    f.finish().await;
}
#[tokio::test]
async fn a_second_actual_session_cannot_read_another_owners_catalogue() {
    let f = Fixture::new().await;
    let c = f.inspect().await;
    let response = f
        .client
        .post(format!("{}/api/v1/login", f.server.url()))
        .json(&json!({"token":f.token.expose()}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let cookie = response.headers()["set-cookie"]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap();
    error(
        f.client
            .post(format!("{}/api/v1/work/read", f.server.url()))
            .header("cookie", cookie)
            .json(&Fixture::read_request(&c))
            .send()
            .await
            .unwrap(),
        StatusCode::NOT_FOUND,
        "work_not_found",
    )
    .await;
    f.finish().await;
}
#[tokio::test]
async fn logout_invalidates_actual_http_authority() {
    let f = Fixture::new().await;
    let c = f.inspect().await;
    let response = f
        .client
        .post(format!("{}/api/v1/logout", f.server.url()))
        .header("cookie", &f.cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    error(
        f.post("read")
            .json(&Fixture::read_request(&c))
            .send()
            .await
            .unwrap(),
        StatusCode::UNAUTHORIZED,
        "authentication_required",
    )
    .await;
    f.finish().await;
}
#[tokio::test]
async fn normal_restart_retains_native_session_but_never_recreates_old_catalogues() {
    let mut f = Fixture::new().await;
    let c = f.inspect().await;
    let config = f.config.clone();
    assert!(f.server.shutdown().await.unwrap().complete);
    f.server = Server::start_with_work_sources(config, Fixture::sources(&f.root))
        .await
        .unwrap();
    assert!(f.server.take_initial_token().is_none());
    error(
        f.post("read")
            .json(&Fixture::read_request(&c))
            .send()
            .await
            .unwrap(),
        StatusCode::NOT_FOUND,
        "work_not_found",
    )
    .await;
    let fresh = f.inspect().await;
    assert_ne!(fresh.catalogue_id(), c.catalogue_id());
    f.finish().await;
}
#[tokio::test]
async fn actual_server_stop_joins_cancelled_http_work_io_and_holds_the_namespace() {
    let f = Fixture::new().await;
    let (entered, release) = f.server.shared.work.pause_for_test();
    let request = f
        .post("inspect")
        .json(&json!({"workspace_id":f.workspace,"kind":"codex"}));
    let response = tokio::spawn(request.send());
    tokio::time::timeout(Duration::from_secs(2), entered)
        .await
        .unwrap()
        .unwrap();
    response.abort();
    let _ = response.await;
    let mut shutdown = tokio::spawn(f.server.shutdown());
    let early = tokio::time::timeout(Duration::from_millis(40), &mut shutdown)
        .await
        .is_ok();
    let locked = matches!(
        Server::start_with_work_sources(f.config, Fixture::sources(&f.root)).await,
        Err(Error::StateInUse)
    );
    release.send(()).unwrap();
    let report = tokio::time::timeout(Duration::from_secs(3), shutdown)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert!(
        !early,
        "shutdown returned before actual inspection IO settled"
    );
    assert!(locked, "actual IO lost the namespace lease");
    assert!(report.complete);
    fs::remove_dir_all(f.root).unwrap();
}
