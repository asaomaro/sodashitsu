use super::{Failure, Result, query, repository::Repository};
use sodashitsu_persist::operation::{Context, OperationPool, Outcome};
use sodashitsu_protocol::git_history::History;
use std::{
    fs,
    os::unix::fs::{DirBuilderExt, PermissionsExt, symlink},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};

pub(super) const GIT: &str = "/usr/bin/git";
const TEST_DEADLINE: Duration = Duration::from_secs(5);

pub(super) struct TestDir(pub(super) PathBuf);

impl TestDir {
    pub(super) fn new() -> Self {
        let path = std::env::temp_dir().join(format!("soda-git-history-{}", uuid::Uuid::new_v4()));
        fs::DirBuilder::new().mode(0o700).create(&path).unwrap();
        Self(path)
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub(in crate::runtime) fn fixture_git(dir: &Path, args: &[&str]) -> String {
    let output = Command::new(GIT)
        .current_dir(dir)
        .env_clear()
        .envs([
            ("GIT_CONFIG_GLOBAL", "/dev/null"),
            ("GIT_CONFIG_NOSYSTEM", "1"),
        ])
        .args([
            "--literal-pathspecs",
            "-c",
            "user.name=Sodashitsu",
            "-c",
            "user.email=test@example.invalid",
        ])
        .args(args)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

fn commit(dir: &Path, file: &str, subject: &str) -> String {
    fs::write(dir.join(file), subject).unwrap();
    fixture_git(dir, &["add", "--", file]);
    fixture_git(dir, &["commit", "-m", subject]);
    fixture_git(dir, &["rev-parse", "HEAD"])
}

async fn worker<T: Send + 'static>(work: impl FnOnce(&Context) -> T + Send + 'static) -> T {
    match OperationPool::new()
        .start(TEST_DEADLINE, |ctx| Ok(work(ctx)))
        .unwrap()
        .wait()
        .await
    {
        Outcome::Finished(Ok(value)) => value,
        other => panic!("{other:?}"),
    }
}

async fn history(project: &Path, tool: Option<&Path>) -> Result<History> {
    let project = project.to_owned();
    let tool = tool.map(Path::to_owned);
    worker(move |ctx| query(ctx, &project, tool.as_deref(), Ok)).await
}

fn json(history: History) -> serde_json::Value {
    serde_json::from_str(&history.encode(uuid::Uuid::new_v4()).unwrap()).unwrap()
}

fn assert_empty(history: History) {
    let result = json(history);
    assert_eq!(result["status"], "history");
    assert_eq!(result["commits"], serde_json::json!([]));
    assert_eq!(result["truncated"], false);
}

#[tokio::test]
async fn git_history_reads_real_parents_and_limits_a_literal_project_subdirectory() {
    let dir = TestDir::new();
    let root = &dir.0;
    let project = root.join(":(literal) project");
    fs::create_dir(&project).unwrap();
    fixture_git(root, &["init", "-b", "main"]);
    let first = commit(root, ":(literal) project/base", "first");
    fixture_git(root, &["switch", "-c", "topic"]);
    let topic = commit(root, ":(literal) project/topic", "topic");
    fixture_git(root, &["switch", "main"]);
    let outside = commit(root, "other", "outside");
    fixture_git(root, &["merge", "--no-ff", "-m", "joined", "topic"]);
    let merged = fixture_git(root, &["rev-parse", "HEAD"]);

    let full = json(history(root, Some(Path::new(GIT))).await.unwrap());
    assert_eq!(full["truncated"], false);
    let commits = full["commits"].as_array().unwrap();
    assert_eq!(commits.len(), 4);
    assert_eq!(commits[0]["id"], merged);
    assert_eq!(commits[0]["parents"], serde_json::json!([outside, topic]));
    assert!(
        commits[0]["decorations"]
            .as_str()
            .unwrap()
            .contains("refs/heads/main")
    );
    assert_eq!(commits.last().unwrap()["id"], first);

    let narrowed = json(history(&project, Some(Path::new(GIT))).await.unwrap());
    let commits = narrowed["commits"].as_array().unwrap();
    assert!(commits.iter().any(|commit| commit["id"] == topic));
    assert!(!commits.iter().any(|commit| commit["id"] == outside));
}

#[tokio::test]
async fn git_history_distinguishes_empty_unsupported_missing_tool_and_no_repository() {
    let dir = TestDir::new();
    let root = &dir.0;
    assert!(matches!(
        history(root, None).await,
        Ok(History::NotRepository)
    ));
    fixture_git(root, &["init", "-b", "main"]);
    assert_eq!(history(root, None).await.err(), Some(Failure::MissingGit));
    assert_empty(history(root, Some(Path::new(GIT))).await.unwrap());

    let nested = root.join("nested");
    fs::create_dir(&nested).unwrap();
    let marker = nested.join(".git");
    symlink(root.join(".git"), &marker).unwrap();
    assert_eq!(
        history(&nested, Some(Path::new(GIT))).await.err(),
        Some(Failure::Unsupported)
    );
    fs::remove_file(&marker).unwrap();
    fs::write(&marker, "gitdir: ../.git\n").unwrap();
    assert_eq!(
        history(&nested, Some(Path::new(GIT))).await.err(),
        Some(Failure::Unsupported)
    );
    fs::remove_file(&marker).unwrap();
    fixture_git(&nested, &["init", "-b", "main"]);
    let commit = commit(&nested, "nearest", "nearest");
    let nearest = json(history(&nested, Some(Path::new(GIT))).await.unwrap());
    assert_eq!(nearest["commits"][0]["id"], commit);
    fs::write(marker.join("commondir"), "../../.git\n").unwrap();
    assert_eq!(
        history(&nested, Some(Path::new(GIT))).await.err(),
        Some(Failure::Unsupported)
    );
}

#[tokio::test]
async fn git_history_recheck_discards_renamed_metadata_and_a_new_nearer_repository() {
    let dir = TestDir::new();
    fixture_git(&dir.0, &["init", "-b", "main"]);
    let project = dir.0.join("project");
    fs::create_dir(&project).unwrap();
    worker(move |ctx| {
        let repository = Repository::find(ctx, &project).unwrap();
        let base = project.parent().unwrap();
        fs::rename(base.join(".git"), base.join("previous")).unwrap();
        fs::create_dir(base.join(".git")).unwrap();
        assert_eq!(repository.recheck(ctx), Err(Failure::Changed));
        let repository = Repository::find(ctx, &project).unwrap();
        fs::create_dir(project.join(".git")).unwrap();
        assert_eq!(repository.recheck(ctx), Err(Failure::Changed));
    })
    .await;
}

pub(super) fn program(dir: &Path, script: &str) -> PathBuf {
    let file = dir.join("test-git");
    fs::write(&file, script).unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o700)).unwrap();
    file
}

#[tokio::test]
async fn git_history_kills_group_after_a_leader_exits_with_stdout_held_open() {
    let dir = TestDir::new();
    let root = &dir.0;
    fixture_git(root, &["init", "-b", "main"]);
    let tool = program(
        root,
        "#!/bin/sh\n/bin/sleep 30 &\nprintf '%s %s' \"$$\" \"$!\" > test-pids\n",
    );
    assert_empty(history(root, Some(&tool)).await.unwrap());
    let pids = fs::read_to_string(root.join(".git/test-pids")).unwrap();
    let mut ids = pids.split_ascii_whitespace();
    let leader = format!("/proc/{}/stat", ids.next().unwrap());
    assert!(fs::read_to_string(leader).is_err(), "leader must be reaped");
    let descendant = format!("/proc/{}/stat", ids.next().unwrap());
    let deadline = std::time::Instant::now() + Duration::from_secs(1);
    loop {
        match fs::read_to_string(&descendant) {
            Ok(stat) if !stat.rsplit_once(") ").unwrap().1.starts_with('Z') => {
                assert!(
                    std::time::Instant::now() < deadline,
                    "descendant still running"
                );
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            _ => break,
        }
    }
}

#[tokio::test]
async fn git_history_stops_and_reaps_a_live_process_at_the_output_limit() {
    let dir = TestDir::new();
    let root = &dir.0;
    fixture_git(root, &["init", "-b", "main"]);
    let tool = program(
        root,
        "#!/bin/sh\nprintf '%s' \"$$\" > test-pid\nexec /usr/bin/yes oversized\n",
    );
    assert_eq!(history(root, Some(&tool)).await.err(), Some(Failure::Limit));
    let pid = fs::read_to_string(root.join(".git/test-pid")).unwrap();
    assert!(
        fs::read_to_string(format!("/proc/{pid}/stat")).is_err(),
        "leader must be reaped"
    );
}
