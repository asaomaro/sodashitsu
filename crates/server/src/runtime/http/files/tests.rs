use super::*;
use crate::runtime::{Config, Error, Server};
use sodashitsu_domain::{SessionDocument, Snapshot, Workspace};
use std::{
    fs,
    os::unix::fs::{DirBuilderExt, PermissionsExt},
};

#[tokio::test]
async fn actual_server_shutdown_waits_for_files_commit_after_http_response_has_finished() {
    let path = std::env::temp_dir().join(format!(
        "soda-files-stop-{}",
        sodashitsu_domain::new_id().unwrap()
    ));
    fs::DirBuilder::new().mode(0o700).create(&path).unwrap();
    let state = path.join("state");
    fs::DirBuilder::new().mode(0o700).create(&state).unwrap();
    let project = path.join("project");
    fs::create_dir(&project).unwrap();
    fs::write(project.join("a.txt"), "before").unwrap();
    let mut w = Workspace::single(project.to_str().unwrap().into(), "/bin/sh".into()).unwrap();
    w.project_dir = Some(project.to_str().unwrap().into());
    let workspace = w.id;
    let mut snapshot = Snapshot::empty(0);
    snapshot.workspaces.push(w);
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
    let mut server = Server::start(config.clone()).await.unwrap();
    let token = server.take_initial_token().unwrap();
    let _ = rustls::crypto::ring::default_provider().install_default();
    let client = reqwest::Client::builder()
        .no_proxy()
        .retry(reqwest::retry::never())
        .timeout(Duration::from_secs(4))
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
    let call = |method: &str, value: serde_json::Value| {
        client
            .post(format!("{}/api/v1/files/{method}", server.url()))
            .header("cookie", &cookie)
            .json(&value)
            .send()
    };
    let response = call("scope", json!({"workspace_id":workspace}))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let scope = core::ScopeReply::parse(&response.bytes().await.unwrap()).unwrap();
    let response = call("read", json!({"scope_id":scope.scope_id(),"path":"a.txt"}))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let document = core::ReadReply::parse(&response.bytes().await.unwrap()).unwrap();
    let (entered, release) = server.shared.workspace_files.pause_committed_for_test();
    let response = call(
        "save",
        json!({"document_id":document.document_id(),"text":"after"}),
    )
    .await
    .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    core::WriteStatus::parse(&response.bytes().await.unwrap()).unwrap();
    tokio::time::timeout(Duration::from_secs(1), entered)
        .await
        .unwrap();
    let mut shutdown = tokio::spawn(server.shutdown());
    let returned = tokio::time::timeout(Duration::from_millis(30), &mut shutdown)
        .await
        .is_ok();
    let locked = matches!(Server::start(config).await, Err(Error::StateInUse));
    assert!(
        !returned,
        "server shutdown returned before actual files commit settled"
    );
    assert!(locked);
    assert_eq!(fs::read_to_string(project.join("a.txt")).unwrap(), "before");
    release.send(()).unwrap();
    assert!(
        tokio::time::timeout(Duration::from_secs(3), shutdown)
            .await
            .unwrap()
            .unwrap()
            .unwrap()
            .complete
    );
    assert_eq!(fs::read_to_string(project.join("a.txt")).unwrap(), "after");
    fs::remove_dir_all(path).unwrap();
}
