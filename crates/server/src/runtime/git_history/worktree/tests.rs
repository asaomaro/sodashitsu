use super::*;
use crate::runtime::git_history::tests::{GIT, TestDir, fixture_git};
use serde_json::{Value, json};
use sodashitsu_persist::operation::{OperationPool, Outcome};
use sodashitsu_workspace_files::Id;
use std::{fs, os::unix::fs::symlink, process::Command, time::Duration};

async fn run<T: Send + 'static>(query: impl FnOnce(&Context) -> T + Send + 'static) -> T {
    let operation = OperationPool::new()
        .start(Duration::from_secs(5), |context| Ok(query(context)))
        .unwrap();
    match operation.wait().await {
        Outcome::Finished(Ok(result)) => result,
        _ => panic!("Git fixture did not finish"),
    }
}

fn workspace() -> Id {
    Id::parse("0452ef55-ed70-4f22-9fd7-0c2b457f8f2e").unwrap()
}

async fn status_json(path: &Path) -> Result<Value> {
    let path = path.to_owned();
    run(move |context| {
        let tool = Tool::system(PathBuf::from(GIT));
        status(context, &path, Some(&tool), |result| {
            let json = result.encode(workspace()).map_err(git_result)?;
            Ok(serde_json::from_str(&json).unwrap())
        })
    })
    .await
}

async fn diff_json(path: &Path, mode: GitDiffMode, file: Option<&str>) -> Result<Value> {
    let path = path.to_owned();
    let selected = file.map(|file| FilePath::parse(file).unwrap());
    let request = GitWorktreeDiffRequest::new(workspace(), mode, selected).unwrap();
    run(move |context| {
        let tool = Tool::system(PathBuf::from(GIT));
        diff(context, &path, Some(&tool), &request, |result| {
            let json = result.encode(workspace(), mode).map_err(git_result)?;
            Ok(serde_json::from_str(&json).unwrap())
        })
    })
    .await
}

#[tokio::test]
async fn git_worktree_reads_real_index_changes_and_bounds_partial_project_files() {
    let dir = TestDir::new();
    let root = &dir.0;
    let project = root.join("project");
    let sibling = root.join("sibling");
    fs::create_dir(&project).unwrap();
    fs::create_dir(&sibling).unwrap();
    fixture_git(root, &["init", "-b", "main"]);
    fs::write(root.join(".gitignore"), "project/ignored\n").unwrap();
    fs::write(project.join("tracked"), "original\n").unwrap();
    fs::write(project.join("recreated"), "delete from index\n").unwrap();
    fs::write(sibling.join("outside"), "old outside\n").unwrap();
    fixture_git(root, &["add", "."]);
    fixture_git(root, &["commit", "-m", "original"]);
    assert_eq!(status_json(root).await.unwrap()["files"], json!([]));

    fs::write(project.join("tracked"), "index\n").unwrap();
    fixture_git(root, &["add", "--", "project/tracked"]);
    fixture_git(root, &["rm", "--cached", "--", "project/recreated"]);
    fs::write(project.join("tracked"), "working\n").unwrap();
    fs::write(project.join("new"), "text\t\n").unwrap();
    fs::write(project.join("ignored"), "ignore this\n").unwrap();
    fs::write(sibling.join("outside"), "KEEP-OUTSIDE\n").unwrap();
    fs::write(
        sibling.join("secret-config"),
        "[private]\n token=KEEP-OUTSIDE\n",
    )
    .unwrap();

    let index = fs::read(root.join(".git/index")).unwrap();
    let head = fixture_git(root, &["rev-parse", "HEAD"]);
    let full = status_json(root).await.unwrap();
    assert!(
        full["files"]
            .as_array()
            .unwrap()
            .contains(&json!({"path":"sibling/outside","status":" M"}))
    );
    let scoped = status_json(&project).await.unwrap();
    assert_eq!(
        scoped["files"],
        json!([
            {"path":"recreated","status":"D "},
            {"path":"tracked","status":"MM"},
            {"path":"new","status":"??"},
            {"path":"recreated","status":"??"},
        ]),
    );

    let staged = diff_json(&project, GitDiffMode::Staged, Some("tracked"))
        .await
        .unwrap();
    assert!(
        staged["patch"]
            .as_str()
            .unwrap()
            .contains("-original\n+index\n")
    );
    let unstaged = diff_json(&project, GitDiffMode::Unstaged, None)
        .await
        .unwrap();
    let single = diff_json(&project, GitDiffMode::Unstaged, Some("tracked"))
        .await
        .unwrap();
    let patch = unstaged["patch"].as_str().unwrap();
    assert!(patch.contains("diff --git a/tracked b/tracked"), "{patch}");
    assert!(patch.contains("-index\n+working\n"));
    assert!(!patch.contains("KEEP-OUTSIDE"));
    assert_eq!(unstaged, single);

    let preview = diff_json(&project, GitDiffMode::Unstaged, Some("new"))
        .await
        .unwrap();
    assert_eq!(preview["status"], "untracked");
    assert_eq!(preview["patch"], "text\t\n");
    for (mode, file) in [
        (GitDiffMode::Staged, "new"),
        (GitDiffMode::Unstaged, "ignored"),
    ] {
        let result = diff_json(&project, mode, Some(file)).await.unwrap();
        assert_eq!(result["status"], "diff");
        assert_eq!(result["patch"], "");
    }
    assert_eq!(
        diff_json(root, GitDiffMode::Unstaged, Some("project")).await,
        Err(Failure::NotFile),
    );
    assert_eq!(fs::read(root.join(".git/index")).unwrap(), index);
    assert_eq!(fixture_git(root, &["rev-parse", "HEAD"]), head);

    let outside = sibling.join("secret-config");
    let denied = run(move |context| {
        let tool = Tool::system(PathBuf::from(GIT));
        with_repository(context, &project, |repository| {
            let tree = repository.worktree().unwrap();
            process::worktree(context, &tree, &tool, |command| {
                command
                    .args(["config", "--file"])
                    .arg(outside)
                    .args(["--get", "private.token"]);
            })
        })
    })
    .await;
    assert_eq!(denied, Err(Failure::Failed));
}

#[tokio::test]
async fn git_worktree_handles_an_unborn_index_and_rejects_unsafe_untracked_content() {
    let dir = TestDir::new();
    let root = &dir.0;
    let outside = TestDir::new();
    fs::write(outside.0.join("outside"), "external\n").unwrap();
    assert_eq!(status_json(root).await.unwrap()["status"], "not_repository");
    fixture_git(root, &["init", "-b", "main"]);
    fs::write(root.join("binary"), b"\x00\xff\xf0binary").unwrap();
    fixture_git(root, &["add", "--", "binary"]);
    let staged = diff_json(root, GitDiffMode::Staged, Some("binary"))
        .await
        .unwrap();
    assert!(staged["patch"].as_str().unwrap().contains("Binary files"));
    symlink(outside.0.join("outside"), root.join("link")).unwrap();
    fs::hard_link(outside.0.join("outside"), root.join("hard")).unwrap();
    fs::write(root.join("not-text"), b"\xff\x00").unwrap();
    for (name, failure) in [
        ("link", files::Failure::Unsupported),
        ("hard", files::Failure::Unsupported),
        ("not-text", files::Failure::Invalid),
    ] {
        assert_eq!(
            diff_json(root, GitDiffMode::Unstaged, Some(name)).await,
            Err(Failure::Scope(failure)),
            "{name}"
        );
    }
    assert!(!root.join(".git/index.lock").exists());
}

#[tokio::test]
async fn git_worktree_does_not_start_a_repository_clean_filter() {
    let dir = TestDir::new();
    let root = &dir.0;
    fixture_git(root, &["init", "-b", "main"]);
    fs::write(root.join("tracked"), "before\n").unwrap();
    fixture_git(root, &["add", "tracked"]);
    fixture_git(root, &["commit", "-m", "original"]);
    fs::write(root.join(".gitattributes"), "tracked filter=fixture\n").unwrap();
    let program = format!("/usr/bin/touch {}/filter-ran", root.display());
    fixture_git(root, &["config", "filter.fixture.clean", &program]);
    fixture_git(root, &["config", "filter.fixture.required", "true"]);
    fs::write(root.join("tracked"), "after\n").unwrap();
    assert_eq!(
        diff_json(root, GitDiffMode::Unstaged, Some("tracked")).await,
        Err(Failure::Failed)
    );
    assert!(!root.join("filter-ran").exists());
    assert_eq!(
        diff_json(root, GitDiffMode::Staged, None).await.unwrap()["patch"],
        ""
    );
}

#[tokio::test]
async fn git_worktree_reports_real_merge_conflicts() {
    let dir = TestDir::new();
    let root = &dir.0;
    fixture_git(root, &["init", "-b", "main"]);
    fs::write(root.join("file"), "base\n").unwrap();
    fixture_git(root, &["add", "file"]);
    fixture_git(root, &["commit", "-m", "base"]);
    fixture_git(root, &["switch", "-c", "other"]);
    fs::write(root.join("file"), "other\n").unwrap();
    fixture_git(root, &["commit", "-am", "other"]);
    fixture_git(root, &["switch", "main"]);
    fs::write(root.join("file"), "main\n").unwrap();
    fixture_git(root, &["commit", "-am", "main"]);
    let merge = Command::new(GIT)
        .current_dir(root)
        .env_clear()
        .args([
            "-c",
            "user.name=Sodashitsu",
            "-c",
            "user.email=test@example.invalid",
            "merge",
            "--no-edit",
            "other",
        ])
        .output()
        .unwrap();
    assert!(!merge.status.success());
    assert_eq!(
        status_json(root).await.unwrap()["files"],
        json!([{"path":"file","status":"UU"}])
    );
    let joint = diff_json(root, GitDiffMode::Unstaged, Some("file"))
        .await
        .unwrap();
    let patch = joint["patch"].as_str().unwrap();
    assert!(patch.contains("* Unmerged path file"));
    assert!(patch.contains("diff --git a/file b/file"));
    assert!(patch.contains("+<<<<<<< HEAD"));
}
