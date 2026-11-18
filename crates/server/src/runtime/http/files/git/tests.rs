use super::*;
use crate::runtime::{git_history::tests::fixture_git, http::AgentHttpFixture};
use std::{fs, path::Path};
use uuid::Uuid;

fn assign(f: &AgentHttpFixture, root: Option<&Path>) {
    let shared = &f.server.shared;
    let source = shared.panes.source();
    let old = source.current().unwrap();
    let mut updated = old.snapshot().clone();
    updated.workspaces[0].project_dir = root.map(|path| path.to_str().unwrap().into());
    source
        .publish_fixture(
            &old,
            Arc::new(sodashitsu_domain::SessionDocument::new(updated).unwrap()),
            &shared.clients,
        )
        .unwrap();
}

fn call(f: &AgentHttpFixture) -> reqwest::RequestBuilder {
    f.client
        .post(format!("{}{PATH}", f.server.url()))
        .header("cookie", &f.cookie)
}

async fn checked(reply: reqwest::Response, status: StatusCode) -> serde_json::Value {
    assert_eq!(reply.status(), status);
    assert_eq!(reply.headers()["cache-control"], "no-store");
    assert_eq!(reply.headers()["content-type"], "application/json");
    reply.json().await.unwrap()
}

#[tokio::test]
async fn actual_git_history_http_scopes_real_repository_and_preserves_file_routes() {
    let f = AgentHttpFixture::new().await;
    let repo = f.root.join("repo");
    let project = repo.join("project");
    fs::create_dir_all(&project).unwrap();
    assign(&f, Some(&project));
    let request = json!({"workspace_id": f.workspace});
    let missing = checked(
        call(&f).json(&request).send().await.unwrap(),
        StatusCode::OK,
    )
    .await;
    assert_eq!(
        missing,
        json!({"version":1,"workspace_id":f.workspace,"status":"not_repository","commits":[],"truncated":false})
    );
    fixture_git(&repo, &["init", "-b", "main"]);
    let empty = checked(
        call(&f).json(&request).send().await.unwrap(),
        StatusCode::OK,
    )
    .await;
    assert_eq!(empty["status"], "history");
    assert_eq!(empty["commits"], json!([]));
    fs::write(project.join("file"), "body").unwrap();
    fixture_git(&repo, &["add", "--", "project/file"]);
    fixture_git(&repo, &["commit", "-m", "valid\u{001b}[31m subject"]);
    let expected = fixture_git(&repo, &["rev-parse", "HEAD"]);
    fs::write(repo.join("outside"), "unrelated").unwrap();
    fixture_git(&repo, &["add", "--", "outside"]);
    fixture_git(&repo, &["commit", "-m", "outside"]);
    let found = checked(
        call(&f).json(&request).send().await.unwrap(),
        StatusCode::OK,
    )
    .await;
    assert_eq!(found["commits"].as_array().unwrap().len(), 1);
    assert_eq!(found["commits"][0]["id"], expected);
    assert_eq!(found["commits"][0]["subject"], "valid\u{fffd}[31m subject");
    assert_eq!(found["commits"][0]["parents"], json!([]));
    let file_scope = f
        .client
        .post(format!("{}/api/v1/files/scope", f.server.url()))
        .header("cookie", &f.cookie)
        .json(&request)
        .send()
        .await
        .unwrap();
    assert_eq!(file_scope.status(), StatusCode::OK);
    assign(&f, None);
    let absent = checked(
        call(&f).json(&request).send().await.unwrap(),
        StatusCode::CONFLICT,
    )
    .await;
    assert_eq!(absent, json!({"error":{"code":"file_stale"}}));
    f.finish().await;
}

#[tokio::test]
async fn actual_git_history_http_rejects_bad_input_and_revoked_login() {
    let f = AgentHttpFixture::new().await;
    let request = json!({"workspace_id": f.workspace});
    let unauth = f
        .client
        .post(format!("{}{PATH}", f.server.url()))
        .json(&request)
        .send()
        .await
        .unwrap();
    assert_eq!(
        checked(unauth, StatusCode::UNAUTHORIZED).await,
        json!({"error":{"code":"authentication_required"}})
    );
    for wrong in [
        json!({"workspace_id": f.workspace, "path": "../../x"}),
        json!({"workspace_id": f.workspace, "argv": ["status"]}),
        json!({"workspace_id": Uuid::nil()}),
    ] {
        let reply = call(&f).json(&wrong).send().await.unwrap();
        assert_eq!(
            checked(reply, StatusCode::BAD_REQUEST).await,
            json!({"error":{"code":"file_invalid"}})
        );
    }
    let wide = " ".repeat(BODY_BYTES + 1);
    let reply = call(&f)
        .header("content-type", "application/json")
        .body(wide)
        .send()
        .await
        .unwrap();
    assert_eq!(reply.status(), StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(reply.headers()["cache-control"], "no-store");
    let method = f
        .client
        .get(format!("{}{PATH}", f.server.url()))
        .header("cookie", &f.cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(method.status(), StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(method.headers()["allow"], "POST");
    let logout = f
        .client
        .post(format!("{}/api/v1/logout", f.server.url()))
        .header("cookie", &f.cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(logout.status(), StatusCode::OK);
    let revoked = call(&f).json(&request).send().await.unwrap();
    assert_eq!(
        checked(revoked, StatusCode::UNAUTHORIZED).await,
        json!({"error":{"code":"authentication_required"}})
    );
    f.finish().await;
}
