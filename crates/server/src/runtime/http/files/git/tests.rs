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
    let wide = " ".repeat(body_limit(PATH).unwrap() + 1);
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

fn commit_diff_call(f: &AgentHttpFixture) -> reqwest::RequestBuilder {
    f.client
        .post(format!("{}{DIFF_PATH}", f.server.url()))
        .header("cookie", &f.cookie)
}

#[tokio::test]
async fn actual_git_commit_diff_http_uses_current_scope_and_returns_safe_patch() {
    let f = AgentHttpFixture::new().await;
    let repo = f.root.join("repo");
    let project = repo.join("project");
    fs::create_dir_all(&project).unwrap();
    assign(&f, Some(&repo));
    fixture_git(&repo, &["init", "-b", "main"]);
    fs::write(project.join("inside"), "first\n").unwrap();
    fs::write(repo.join("outside"), "outside before\n").unwrap();
    fixture_git(&repo, &["add", "--", "."]);
    fixture_git(&repo, &["commit", "-m", "initial"]);
    fs::write(project.join("inside"), "after\tcolumn\x1b[31m\n").unwrap();
    fs::write(repo.join("outside"), "out of project\n").unwrap();
    fixture_git(&repo, &["add", "--", "."]);
    fixture_git(&repo, &["commit", "-m", "two paths"]);
    let id = fixture_git(&repo, &["rev-parse", "HEAD"]);
    let before = fs::read(repo.join(".git/index")).unwrap();

    let request = json!({"workspace_id":f.workspace,"commit_id":id,"path":null});
    let entire = checked(
        commit_diff_call(&f).json(&request).send().await.unwrap(),
        StatusCode::OK,
    )
    .await;
    assert_eq!(entire["status"], "diff");
    assert!(
        entire["patch"]
            .as_str()
            .unwrap()
            .contains("+out of project\n")
    );
    let directory = json!({"workspace_id":f.workspace,"commit_id":id,"path":"project"});
    let refusal = checked(
        commit_diff_call(&f).json(&directory).send().await.unwrap(),
        StatusCode::CONFLICT,
    )
    .await;
    assert_eq!(refusal, json!({"error":{"code":"git_path_not_file"}}));

    assign(&f, Some(&project));
    let file = json!({"workspace_id":f.workspace,"commit_id":id,"path":"inside"});
    let narrow = checked(
        commit_diff_call(&f).json(&file).send().await.unwrap(),
        StatusCode::OK,
    )
    .await;
    assert_eq!(narrow["workspace_id"], json!(f.workspace));
    assert_eq!(narrow["commit_id"], id);
    let patch = narrow["patch"].as_str().unwrap();
    assert!(patch.contains("diff --git a/inside b/inside"));
    assert!(patch.contains("+after\tcolumn\u{fffd}[31m\n"));
    assert!(!patch.contains("out of project") && !patch.contains('\u{1b}'));

    let wrong = json!({"workspace_id":f.workspace,"commit_id":fixture_git(&repo,&["rev-parse","HEAD:project/inside"]),"path":null});
    let empty = checked(
        commit_diff_call(&f).json(&wrong).send().await.unwrap(),
        StatusCode::OK,
    )
    .await;
    assert_eq!(empty["status"], "not_commit");
    assert_eq!(empty["patch"], "");
    let mut missing = request.clone();
    missing["commit_id"] = json!("0".repeat(40));
    let empty = checked(
        commit_diff_call(&f).json(&missing).send().await.unwrap(),
        StatusCode::OK,
    )
    .await;
    assert_eq!(empty["status"], "commit_not_found");
    assert_eq!(empty["patch"], "");
    let history = checked(
        call(&f)
            .json(&json!({"workspace_id":f.workspace}))
            .send()
            .await
            .unwrap(),
        StatusCode::OK,
    )
    .await;
    assert_eq!(history["commits"][0]["id"], id);
    assert_eq!(fs::read(repo.join(".git/index")).unwrap(), before);
    f.finish().await;
}

#[tokio::test]
async fn actual_git_commit_diff_http_rejects_untrusted_input_and_session() {
    let f = AgentHttpFixture::new().await;
    let request = json!({"workspace_id":f.workspace,"commit_id":"a".repeat(40),"path":null});
    let unauth = f
        .client
        .post(format!("{}{DIFF_PATH}", f.server.url()))
        .json(&request)
        .send()
        .await
        .unwrap();
    assert_eq!(unauth.status(), StatusCode::UNAUTHORIZED);
    for (field, value) in [
        ("path", json!("../outside")),
        ("commit_id", json!("HEAD")),
        ("argv", json!(["--output=/tmp/fixture"])),
    ] {
        let mut input = request.clone();
        input[field] = value;
        let invalid = checked(
            commit_diff_call(&f).json(&input).send().await.unwrap(),
            StatusCode::BAD_REQUEST,
        )
        .await;
        assert_eq!(invalid, json!({"error":{"code":"file_invalid"}}));
    }
    let encoded = serde_json::to_string(&request)
        .unwrap()
        .replace("\"path\":null", "\"path\":null,\"path\":null");
    let duplicate = commit_diff_call(&f)
        .header("content-type", "application/json")
        .body(encoded)
        .send()
        .await
        .unwrap();
    assert_eq!(duplicate.status(), StatusCode::BAD_REQUEST);
    let large = commit_diff_call(&f)
        .header("content-type", "application/json")
        .body(vec![b' '; core::limits::SMALL_BYTES + 1])
        .send()
        .await
        .unwrap();
    assert_eq!(large.status(), StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(large.headers()["cache-control"], "no-store");
    let logout = f
        .client
        .post(format!("{}/api/v1/logout", f.server.url()))
        .header("cookie", &f.cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(logout.status(), StatusCode::OK);
    let denied = commit_diff_call(&f).json(&request).send().await.unwrap();
    assert_eq!(denied.status(), StatusCode::UNAUTHORIZED);
    f.finish().await;
}

fn git_worktree_call(f: &AgentHttpFixture, path: &str) -> reqwest::RequestBuilder {
    f.client
        .post(format!("{}{path}", f.server.url()))
        .header("cookie", &f.cookie)
}

#[tokio::test]
async fn actual_git_worktree_http_uses_current_project_and_reports_three_read_modes() {
    let f = AgentHttpFixture::new().await;
    let repo = f.root.join("worktree-http");
    let project = repo.join("project");
    let new_project = f.root.join("new-project");
    fs::create_dir_all(&project).unwrap();
    fs::create_dir_all(&new_project).unwrap();
    fixture_git(&repo, &["init", "-b", "main"]);
    fs::write(project.join("file"), "base\n").unwrap();
    fixture_git(&repo, &["add", "project/file"]);
    fixture_git(&repo, &["commit", "-m", "base"]);
    fs::write(project.join("file"), "index\n").unwrap();
    fixture_git(&repo, &["add", "project/file"]);
    fs::write(project.join("file"), "working\n").unwrap();
    fs::write(project.join("new"), "new text\n").unwrap();
    fs::write(repo.join("external"), "external scope\n").unwrap();
    assign(&f, Some(&project));
    let request = json!({"workspace_id":f.workspace});
    let report = checked(
        git_worktree_call(&f, STATUS_PATH)
            .json(&request)
            .send()
            .await
            .unwrap(),
        StatusCode::OK,
    )
    .await;
    assert_eq!(
        report,
        json!({
            "version":1, "workspace_id":f.workspace, "status":"changes",
            "files":[{"path":"file","status":"MM"},{"path":"new","status":"??"}],
        })
    );
    for (mode, path, expected, contents) in [
        ("staged", Some("file"), "diff", "-base\n+index\n"),
        ("unstaged", None, "diff", "-index\n+working\n"),
        ("unstaged", Some("new"), "untracked", "new text\n"),
    ] {
        let reply = checked(
            git_worktree_call(&f, WORKTREE_DIFF_PATH)
                .json(&json!({
                    "workspace_id":f.workspace, "mode":mode, "path":path,
                }))
                .send()
                .await
                .unwrap(),
            StatusCode::OK,
        )
        .await;
        assert_eq!(reply["mode"], mode);
        assert_eq!(reply["status"], expected);
        let patch = reply["patch"].as_str().unwrap();
        assert!(patch.contains(contents) && !patch.contains("external scope"));
    }
    assign(&f, Some(&new_project));
    let new_report = checked(
        git_worktree_call(&f, STATUS_PATH)
            .json(&request)
            .send()
            .await
            .unwrap(),
        StatusCode::OK,
    )
    .await;
    assert_eq!(new_report["status"], "not_repository");
    let diff = checked(
        git_worktree_call(&f, WORKTREE_DIFF_PATH)
            .json(&json!({
                "workspace_id":f.workspace, "mode":"unstaged", "path":null,
            }))
            .send()
            .await
            .unwrap(),
        StatusCode::OK,
    )
    .await;
    assert_eq!(diff["status"], "not_repository");
    assert_eq!(diff["patch"], "");
    f.finish().await;
}

#[tokio::test]
async fn actual_git_worktree_http_rejects_unknown_oversize_and_revoked_requests() {
    let f = AgentHttpFixture::new().await;
    let repo = f.root.join("worktree-invalid");
    fs::create_dir_all(&repo).unwrap();
    assign(&f, Some(&repo));
    let report = json!({"workspace_id":f.workspace});
    let diff = json!({"workspace_id":f.workspace, "mode":"staged", "path":null});
    for (path, body) in [(STATUS_PATH, report), (WORKTREE_DIFF_PATH, diff)] {
        let url = format!("{}{path}", f.server.url());
        let denied = f.client.post(url).json(&body).send().await.unwrap();
        assert_eq!(
            checked(denied, StatusCode::UNAUTHORIZED).await,
            json!({"error":{"code":"authentication_required"}})
        );
        let duplicate = format!(
            "{{\"workspace_id\":\"{}\",{}",
            f.workspace,
            &body.to_string()[1..]
        );
        let rejected = git_worktree_call(&f, path)
            .header("content-type", "application/json")
            .body(duplicate)
            .send()
            .await
            .unwrap();
        assert_eq!(
            checked(rejected, StatusCode::BAD_REQUEST).await,
            json!({"error":{"code":"file_invalid"}})
        );
        let mut unknown = body.clone();
        unknown["cwd"] = json!("/anywhere");
        let rejected = git_worktree_call(&f, path)
            .json(&unknown)
            .send()
            .await
            .unwrap();
        assert_eq!(
            checked(rejected, StatusCode::BAD_REQUEST).await,
            json!({"error":{"code":"file_invalid"}})
        );
        let wide = git_worktree_call(&f, path)
            .header("content-type", "application/json")
            .body(" ".repeat(body_limit(path).unwrap() + 1))
            .send()
            .await
            .unwrap();
        assert_eq!(wide.status(), StatusCode::PAYLOAD_TOO_LARGE);
        assert_eq!(wide.headers()["cache-control"], "no-store");
    }
    let logout = f
        .client
        .post(format!("{}/api/v1/logout", f.server.url()))
        .header("cookie", &f.cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(logout.status(), StatusCode::OK);
    let request = json!({"workspace_id":f.workspace});
    assert_eq!(
        checked(
            git_worktree_call(&f, STATUS_PATH)
                .json(&request)
                .send()
                .await
                .unwrap(),
            StatusCode::UNAUTHORIZED
        )
        .await,
        json!({"error":{"code":"authentication_required"}}),
    );
    f.finish().await;
}

#[tokio::test]
async fn graph_returns_one_real_git_observation_for_merge_and_project_subdirectory() {
    use std::process::Command;
    let f = AgentHttpFixture::new().await;
    let repo = f.root.join("graph-repo");
    let project = repo.join("project");
    fs::create_dir_all(&project).unwrap();
    assign(&f, Some(&project));
    let request = json!({"workspace_id": f.workspace});
    let fetch = || {
        f.client
            .post(format!("{}{GRAPH_PATH}", f.server.url()))
            .header("cookie", &f.cookie)
            .json(&request)
            .send()
    };
    assert_eq!(
        checked(fetch().await.unwrap(), StatusCode::OK).await["status"],
        "not_repository"
    );
    fixture_git(&repo, &["init", "-b", "main"]);
    assert_eq!(
        checked(fetch().await.unwrap(), StatusCode::OK).await["text"],
        ""
    );
    fs::write(project.join("base"), "base").unwrap();
    fixture_git(&repo, &["add", "."]);
    fixture_git(&repo, &["commit", "-m", "base"]);
    fixture_git(&repo, &["checkout", "-b", "topic"]);
    fs::write(project.join("topic"), "topic").unwrap();
    fixture_git(&repo, &["add", "."]);
    fixture_git(&repo, &["commit", "-m", "topic"]);
    fixture_git(&repo, &["checkout", "main"]);
    fs::write(repo.join("outside"), "outside").unwrap();
    fixture_git(&repo, &["add", "."]);
    fixture_git(&repo, &["commit", "-m", "outside"]);
    fixture_git(&repo, &["merge", "--no-ff", "topic", "-m", "merge"]);
    fixture_git(&repo, &["commit", "--allow-empty", "-m", "empty commit"]);
    let empty_oid = fixture_git(&repo, &["rev-parse", "HEAD"]);
    for cwd in [&repo, &project] {
        assign(&f, Some(cwd));
        let actual = checked(fetch().await.unwrap(), StatusCode::OK).await;
        let expected = Command::new("/usr/bin/git")
            .current_dir(cwd)
            .env_clear()
            .envs([
                ("LC_ALL", "C"),
                ("GIT_CONFIG_GLOBAL", "/dev/null"),
                ("GIT_CONFIG_NOSYSTEM", "1"),
            ])
            .args([
                "log",
                "--graph",
                "--format=%H %s %d",
                "--decorate",
                "--all",
                "--no-color",
                "-n",
                "150",
                "--",
                ".",
            ])
            .output()
            .unwrap();
        assert!(expected.status.success());
        let expected = String::from_utf8(expected.stdout).unwrap();
        assert!(!expected.contains(&empty_oid));
        assert_eq!(actual["text"], expected);
        assert_eq!(actual["status"], "graph");
        assert_eq!(actual["truncated"], false);
    }
    f.finish().await;
}
