use super::{
    Failure, Result, history_in_repository, process::Tool, query, repository::Repository,
    with_pinned_repository,
};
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

#[cfg(target_os = "linux")]
#[tokio::test]
async fn fork_worktree_preview_reads_real_git_and_checks_checkout_collisions() {
    use super::fork_preview::{self, Unavailable};

    let sandbox = TestDir::new();
    let main = sandbox.0.join("real-repo");
    let nested = main.join("nested");
    let linked = sandbox.0.join("linked");
    let state = sandbox.0.join("state");
    let unborn = sandbox.0.join("unborn");
    let broken = sandbox.0.join("broken");
    fs::create_dir_all(&nested).unwrap();
    fs::create_dir(&state).unwrap();
    fs::create_dir(&unborn).unwrap();
    fs::create_dir(&broken).unwrap();
    fixture_git(&unborn, &["init", "-q"]);
    fixture_git(&broken, &["init", "-q", "-b", "main"]);
    commit(&broken, "file", "an existing commit");
    fixture_git(&broken, &["branch", "still-valid"]);
    fs::write(
        broken.join(".git/refs/heads/main"),
        format!("{}\n", "f".repeat(40)),
    )
    .unwrap();
    fixture_git(&main, &["init", "-q", "-b", "main"]);
    commit(&main, "tracked", "original");
    fixture_git(
        &main,
        &["worktree", "add", "-qb", "linked", linked.to_str().unwrap()],
    );
    fs::write(main.join("tracked"), "changed").unwrap();
    fs::write(nested.join("new"), "untracked").unwrap();
    fixture_git(&main, &["branch", "occupied-parent"]);
    fixture_git(&main, &["branch", "occupied-child/leaf"]);
    fixture_git(&main, &["pack-refs", "--all"]);
    let refs = fixture_git(&main, &["show-ref", "--heads"]);
    let index = fs::read(main.join(".git/index")).unwrap();

    let main_at = main.clone();
    let state_at = state.clone();
    worker(move |context| {
        let tool = Tool::system(PathBuf::from(GIT));
        let read = |cwd: &Path, branch| {
            let cwd = sodashitsu_workspace_files::open_project(context, cwd).unwrap();
            fork_preview::read(context, &cwd, &state_at, branch, 9, Some(&tool)).unwrap()
        };
        let main_details = read(&nested, Some("feature/X")).ok().unwrap();
        let row = serde_json::to_value(&main_details).unwrap();
        assert_eq!(row["repo_root"], main_at.to_str().unwrap());
        assert_eq!(row["repo_name"], "real-repo");
        assert_eq!(row["suggested_branch"], "worktree/calm-cloud-0009");
        assert_eq!(
            row["target_path"],
            state_at
                .join("worktrees/real-repo/feature-x")
                .to_str()
                .unwrap()
        );
        assert_eq!(row["branch_exists"], false);
        assert_eq!(row["target_occupied"], false);
        let revision = row["checkout_revision"].as_str().unwrap();
        assert_eq!(revision.len(), 43);
        assert!(
            revision
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        );
        let same = serde_json::to_value(read(&nested, Some("feature/X")).ok().unwrap()).unwrap();
        assert_eq!(same["checkout_revision"], revision);
        let different_branch =
            serde_json::to_value(read(&nested, Some("feature-x")).ok().unwrap()).unwrap();
        assert_eq!(different_branch["target_path"], row["target_path"]);
        assert_ne!(different_branch["checkout_revision"], revision);
        assert!(!state_at.join("worktrees").exists());
        assert_eq!(
            fork_preview::dirty_count(context, &main_at, main_details.repo_identity, Some(&tool)),
            Ok(Some(2))
        );
        assert!(!matches!(
            fork_preview::dirty_count(context, &linked, main_details.repo_identity, Some(&tool)),
            Ok(Some(_))
        ));
        let linked_details = read(&linked, Some("main")).ok().unwrap();
        assert!(!matches!(
            fork_preview::dirty_count(context, &linked, linked_details.repo_identity, Some(&tool)),
            Ok(Some(_))
        ));
        let row = serde_json::to_value(linked_details).unwrap();
        assert_eq!(row["repo_root"], linked.to_str().unwrap());
        assert_eq!(row["repo_name"], "real-repo");
        assert_eq!(row["branch_exists"], true);
        assert!(matches!(
            read(&nested, Some("occupied-parent/leaf")),
            Err(Unavailable::BranchNameConflict)
        ));
        assert!(matches!(
            read(&nested, Some("occupied-child")),
            Err(Unavailable::BranchNameConflict)
        ));

        let occupied = state_at.join("worktrees/real-repo/feature-x");
        fs::create_dir_all(occupied.parent().unwrap()).unwrap();
        symlink(state_at.join("missing"), occupied).unwrap();
        let row = serde_json::to_value(read(&nested, Some("feature-x")).ok().unwrap()).unwrap();
        assert_eq!(row["branch_exists"], false);
        assert_eq!(row["target_occupied"], true);
        let stale = state_at.join("worktrees/real-repo/registered");
        fixture_git(
            &main_at,
            &["worktree", "add", "--detach", stale.to_str().unwrap()],
        );
        fs::rename(&stale, state_at.join("moved-registered")).unwrap();
        assert!(!stale.exists());
        let row = serde_json::to_value(read(&nested, Some("registered")).ok().unwrap()).unwrap();
        assert_eq!(row["target_occupied"], true);
        assert!(matches!(
            read(&nested, Some("../outside")),
            Err(Unavailable::InvalidBranch)
        ));
        assert!(matches!(
            read(&nested, Some("@{-1}")),
            Err(Unavailable::InvalidBranch)
        ));
        assert!(matches!(read(&unborn, None), Err(Unavailable::NoHead)));
        let broken = sodashitsu_workspace_files::open_project(context, &broken).unwrap();
        assert!(matches!(
            fork_preview::read(context, &broken, &state_at, None, 9, Some(&tool)),
            Err(Failure::Failed)
        ));
        assert!(matches!(
            read(&state_at, None),
            Err(Unavailable::NotGitRepository)
        ));
    })
    .await;
    assert_eq!(fixture_git(&main, &["show-ref", "--heads"]), refs);
    assert_eq!(fs::read(main.join(".git/index")).unwrap(), index);
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn fork_checkout_revision_changes_with_head_and_working_directory() {
    use super::fork_preview;

    let sandbox = TestDir::new();
    let nested = sandbox.0.join("nested");
    fs::create_dir(&nested).unwrap();
    fixture_git(&sandbox.0, &["init", "-qb", "main"]);
    fixture_git(&sandbox.0, &["commit", "-qm", "first", "--allow-empty"]);
    let source = sandbox.0.clone();
    worker(move |context| {
        let tool = Tool::system(PathBuf::from(GIT));
        let read_revision = |path: &Path| {
            let cwd = sodashitsu_workspace_files::open_project(context, path).unwrap();
            let details =
                fork_preview::read(context, &cwd, &source, Some("candidate"), 0, Some(&tool))
                    .unwrap()
                    .ok()
                    .unwrap();
            serde_json::to_value(details).unwrap()["checkout_revision"].clone()
        };
        let before = read_revision(&source);
        assert_ne!(before, read_revision(&nested));
        fixture_git(&source, &["commit", "-qm", "next", "--allow-empty"]);
        assert_ne!(before, read_revision(&source));
    })
    .await;
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn fork_checkout_git_command_materializes_only_the_prepared_destination() {
    use super::process::{CheckoutCommand, CheckoutStep};

    let sandbox = TestDir::new();
    let source = sandbox.0.join("source");
    let target = sandbox.0.join("destination");
    let hook = sandbox.0.join("unwanted-hook");
    let filter = sandbox.0.join("unwanted-filter");
    fs::create_dir(&source).unwrap();
    fs::create_dir(&target).unwrap();
    fixture_git(&source, &["init", "-qb", "main"]);
    fs::write(source.join("payload"), b"committed").unwrap();
    fs::write(source.join(".gitattributes"), b"payload filter=review\n").unwrap();
    fixture_git(&source, &["add", ".gitattributes", "payload"]);
    fixture_git(&source, &["commit", "-qm", "initial"]);
    let head = fixture_git(&source, &["rev-parse", "HEAD"]);
    fs::write(source.join("payload"), b"local changes").unwrap();
    let index = fs::read(source.join(".git/index")).unwrap();
    let hook_file = source.join(".git/hooks/post-checkout");
    fs::write(
        &hook_file,
        format!("#!/bin/sh\ntouch '{}'\n", hook.display()),
    )
    .unwrap();
    fs::set_permissions(&hook_file, fs::Permissions::from_mode(0o755)).unwrap();
    fixture_git(
        &source,
        &[
            "config",
            "filter.review.smudge",
            &format!("/bin/sh -c 'touch {}; cat'", filter.display()),
        ],
    );
    let actual_source = source.clone();
    let actual_target = target.clone();
    let expected_head = head.clone();
    let result = worker(move |context| {
        use sodashitsu_persist::file::{DirectoryPolicy, ParentDir};

        let tool = Tool::system(PathBuf::from(GIT));
        let open = |path: &Path| {
            ParentDir::open_with_policy(context, path, DirectoryPolicy::project()).unwrap()
        };
        let metadata = actual_source.join(".git");
        let common = open(&metadata);
        let project = open(&actual_source);
        let destination = open(&actual_target);
        let complete = |step| {
            CheckoutCommand::prepare(context, &project, &common, &destination, &tool, step)
                .unwrap()
                .run(context, |spawn| spawn.launch().map_err(super::io_failure))
                .unwrap()
        };
        assert!(
            complete(CheckoutStep::Register {
                branch: "worktree/test",
                head: &expected_head
            })
            .success()
        );
        assert!(!destination.path().join("payload").exists());
        complete(CheckoutStep::Materialize {
            head: &expected_head,
        })
    })
    .await;
    assert!(result.success());
    assert_eq!(fixture_git(&target, &["rev-parse", "HEAD"]), head);
    assert_eq!(
        fixture_git(&target, &["branch", "--show-current"]),
        "worktree/test"
    );
    assert_eq!(fs::read(target.join("payload")).unwrap(), b"committed");
    assert_eq!(fs::read(source.join("payload")).unwrap(), b"local changes");
    assert_eq!(fs::read(source.join(".git/index")).unwrap(), index);
    assert!(!hook.exists() && !filter.exists());
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn fork_checkout_rejects_changed_head_and_authority_before_writing() {
    use super::{checkout, fork_preview};
    use sodashitsu_persist::file::{DirectoryPolicy, ParentDir};

    let sandbox = TestDir::new();
    let source = sandbox.0.join("project");
    let state = sandbox.0.join("state");
    fs::create_dir(&source).unwrap();
    fs::DirBuilder::new().mode(0o700).create(&state).unwrap();
    fixture_git(&source, &["init", "-qb", "main"]);
    commit(&source, "tracked", "first");
    let source_at = source.clone();
    let state_at = state.clone();
    let head = worker(move |context| {
        let git = Tool::system(PathBuf::from(GIT));
        let cwd =
            ParentDir::open_with_policy(context, &source_at, DirectoryPolicy::project()).unwrap();
        let state_identity = ParentDir::open(context, &state_at).unwrap().identity();
        let revision = |branch: &str| {
            fork_preview::read(context, &cwd, &state_at, Some(branch), 0, Some(&git))
                .unwrap()
                .ok()
                .unwrap()
                .checkout_revision
                .unwrap()
        };
        let start = |spawn: sodashitsu_persist::file::DirectorySpawn<'_>| {
            spawn.launch().map_err(super::io_failure)
        };
        let create = |revision: &str, authorize: fn(&Path) -> Result<()>| {
            checkout::create(
                context,
                &cwd,
                checkout::Request {
                    state_root: &state_at,
                    state_identity,
                    branch: "feature/x",
                    revision,
                },
                &git,
                authorize,
                start,
            )
        };
        let first = revision("feature/x");
        commit(&source_at, "tracked", "second");
        assert!(matches!(
            create(&first, |_| Ok(())).unwrap(),
            checkout::Effect::Rejected(checkout::Rejection::Checkout(
                checkout::CheckoutRejection::Changed
            ))
        ));
        let current = revision("feature/x");
        assert!(matches!(
            create(&current, |_| Err(Failure::Changed)),
            Err(Failure::Changed)
        ));
        assert!(!state_at.join("worktrees").exists());

        let result = checkout::create(
            context,
            &cwd,
            checkout::Request {
                state_root: &state_at,
                state_identity,
                branch: "feature/x",
                revision: &current,
            },
            &git,
            |_| {
                commit(&source_at, "tracked", "raced");
                Ok(())
            },
            |_| panic!("a changed HEAD must never start Git"),
        );
        assert!(matches!(
            result.unwrap(),
            checkout::Effect::Rejected(checkout::Rejection::Checkout(
                checkout::CheckoutRejection::Changed
            ))
        ));
        assert!(!state_at.join("worktrees").exists());

        let current = revision("feature/x");
        let result = checkout::create(
            context,
            &cwd,
            checkout::Request {
                state_root: &state_at,
                state_identity,
                branch: "feature/x",
                revision: &current,
            },
            &Tool::Fixture(PathBuf::from(GIT)),
            |_| panic!("checkout capability must be checked first"),
            start,
        );
        assert!(matches!(result, Err(Failure::Unsupported)));
        assert!(!state_at.join("worktrees").exists());

        let late_path = state_at.join("worktrees/project/feature-late");
        let late_revision = revision("feature/late");
        let result = checkout::create(
            context,
            &cwd,
            checkout::Request {
                state_root: &state_at,
                state_identity,
                branch: "feature/late",
                revision: &late_revision,
            },
            &git,
            |_| Ok(()),
            |_| {
                fs::rename(&late_path, late_path.with_file_name("relocated")).unwrap();
                fs::create_dir(&late_path).unwrap();
                Err(Failure::Changed)
            },
        );
        assert!(matches!(
            result.unwrap(),
            checkout::Effect::NotStarted(path) if path == late_path
        ));
        assert!(late_path.is_dir());
        assert!(fixture_git(&source_at, &["branch", "--list", "feature/late"]).is_empty());
        let expected = state_at.join("worktrees/project/feature-x");

        let checkout::Effect::Created(location) = create(&current, |_| Ok(())).unwrap() else {
            panic!("the checkout should have been created");
        };
        assert_eq!(location.path, expected);
        let destination = ParentDir::open(context, &expected).unwrap();
        assert_eq!(destination.identity(), location.identity);
        assert!(matches!(
            create(&current, |_| Ok(())).unwrap(),
            checkout::Effect::Rejected(checkout::Rejection::Checkout(
                checkout::CheckoutRejection::BranchExists
            ))
        ));
        fixture_git(&source_at, &["rev-parse", "HEAD"])
    })
    .await;
    let destination = state.join("worktrees/project/feature-x");
    assert_eq!(fixture_git(&destination, &["rev-parse", "HEAD"]), head);
    assert_eq!(fixture_git(&source, &["branch", "--show-current"]), "main");
}

async fn history(project: &Path, tool: Option<Tool>) -> Result<History> {
    let project = project.to_owned();
    worker(move |ctx| query(ctx, &project, tool.as_ref(), Ok)).await
}

async fn scoped_history(project: &Path) -> Result<History> {
    let project = project.to_owned();
    worker(move |context| {
        let root = sodashitsu_workspace_files::open_project(context, &project)
            .map_err(|_| Failure::Changed)?;
        with_pinned_repository(context, root, |repository| {
            history_in_repository(context, repository, Some(&system_git()))
        })
        .map(|(history, _)| history)
    })
    .await
}

fn system_git() -> Tool {
    Tool::system(PathBuf::from(GIT))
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

    let full = json(history(root, Some(system_git())).await.unwrap());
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

    let narrowed = json(history(&project, Some(system_git())).await.unwrap());
    let held = scoped_history(&project).await.unwrap().to_value();
    assert_eq!(narrowed["commits"], held["commits"]);
    assert_eq!(narrowed["truncated"], held["truncated"]);
    let commits = narrowed["commits"].as_array().unwrap();
    assert!(commits.iter().any(|commit| commit["id"] == topic));
    assert!(!commits.iter().any(|commit| commit["id"] == outside));
}

#[tokio::test]
async fn git_history_caps_the_matching_commits_after_filtering_the_fixed_project() {
    use sodashitsu_protocol::git_history::MAX_COMMITS;

    let dir = TestDir::new();
    let root = &dir.0;
    let project = root.join("project");
    fs::create_dir(&project).unwrap();
    fixture_git(root, &["init", "-b", "main"]);
    for index in 0..MAX_COMMITS {
        let subject = format!("scoped change {index}");
        fs::write(project.join("note"), &subject).unwrap();
        fixture_git(root, &["add", "--", "project/note"]);
        fixture_git(root, &["commit", "-qm", &subject]);
    }
    let outside = commit(root, "outside.txt", "outside only");
    let exact = scoped_history(&project).await.unwrap().to_value();
    let entries = exact["commits"].as_array().unwrap();
    assert_eq!(entries.len(), MAX_COMMITS);
    assert!(!entries.iter().any(|commit| commit["id"] == outside));
    assert_eq!(exact["truncated"], false);
    let oldest = entries.last().unwrap()["id"].as_str().unwrap().to_owned();
    let first_patch = |project: PathBuf, oid: String| async move {
        let oid = sodashitsu_workspace_files::GitObjectId::parse(&oid).unwrap();
        worker(move |context| {
            let pinned = sodashitsu_workspace_files::open_project(context, &project)
                .map_err(|_| Failure::Changed)?;
            with_pinned_repository(context, pinned, |repository| {
                super::diff::scoped_patch(context, repository, Some(&system_git()), &oid, None)
            })
            .map(|(diff, _)| diff.to_value())
        })
        .await
        .unwrap()
    };
    let included = first_patch(project.clone(), oldest.clone()).await;
    assert_eq!(included["status"], "diff");
    assert!(
        included["patch"]
            .as_str()
            .unwrap()
            .contains("+scoped change 0")
    );

    let newest = commit(root, "project/note", "one more scoped change");
    let limited = scoped_history(&project).await.unwrap().to_value();
    let entries = limited["commits"].as_array().unwrap();
    assert_eq!(entries.len(), MAX_COMMITS);
    assert_eq!(entries[0]["id"], newest);
    assert!(!entries.iter().any(|commit| commit["id"] == oldest));
    assert_eq!(limited["truncated"], true);
    let missing = first_patch(project, oldest).await;
    assert_eq!(
        missing,
        serde_json::json!({"status":"commit_not_found","patch":""})
    );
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
    assert_empty(history(root, Some(system_git())).await.unwrap());

    let nested = root.join("nested");
    fs::create_dir(&nested).unwrap();
    let marker = nested.join(".git");
    symlink(root.join(".git"), &marker).unwrap();
    assert_eq!(
        history(&nested, Some(system_git())).await.err(),
        Some(Failure::Unsupported)
    );
    fs::remove_file(&marker).unwrap();
    fs::write(&marker, "gitdir: ../.git\n").unwrap();
    assert_eq!(
        history(&nested, Some(system_git())).await.err(),
        Some(Failure::Unsupported)
    );
    fs::remove_file(&marker).unwrap();
    fixture_git(&nested, &["init", "-b", "main"]);
    let commit = commit(&nested, "nearest", "nearest");
    let nearest = json(history(&nested, Some(system_git())).await.unwrap());
    assert_eq!(nearest["commits"][0]["id"], commit);
    fs::write(marker.join("commondir"), "../../.git\n").unwrap();
    assert_eq!(
        history(&nested, Some(system_git())).await.err(),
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
    assert_empty(history(root, Some(Tool::Fixture(tool))).await.unwrap());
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
    assert_eq!(
        history(root, Some(Tool::Fixture(tool))).await.err(),
        Some(Failure::Limit)
    );
    let pid = fs::read_to_string(root.join(".git/test-pid")).unwrap();
    assert!(
        fs::read_to_string(format!("/proc/{pid}/stat")).is_err(),
        "leader must be reaped"
    );
}

#[tokio::test]
async fn git_history_keeps_empty_commits_and_restores_refs_ignored_by_local_preferences() {
    let dir = TestDir::new();
    let root = &dir.0;
    fixture_git(root, &["init", "-b", "main"]);
    fixture_git(root, &["commit", "--allow-empty", "-m", "initial empty"]);
    let initial = fixture_git(root, &["rev-parse", "HEAD"]);
    let first = json(history(root, Some(system_git())).await.unwrap());
    assert_eq!(first["commits"][0]["id"], initial);
    let changed = commit(root, "file", "changed");
    fixture_git(root, &["commit", "--allow-empty", "-m", "empty tip"]);
    let tip = fixture_git(root, &["rev-parse", "HEAD"]);
    fixture_git(root, &["tag", "checked"]);
    fixture_git(root, &["config", "log.excludeDecoration", "refs/*"]);
    let view = json(history(root, Some(system_git())).await.unwrap());
    let rows = view["commits"].as_array().unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0]["id"], tip);
    assert_eq!(rows[0]["parents"], serde_json::json!([changed]));
    let decorations = rows[0]["decorations"].as_str().unwrap();
    assert!(decorations.contains("HEAD -> refs/heads/main"));
    assert!(decorations.contains("refs/tags/checked"));
    assert_eq!(rows[2]["id"], initial);
}

#[tokio::test]
async fn git_history_rejects_shared_objects_and_cannot_read_a_symlinked_external_commit() {
    let dir = TestDir::new();
    let source = dir.0.join("source");
    let shared = dir.0.join("shared");
    let normal = dir.0.join("normal");
    fs::create_dir(&source).unwrap();
    fixture_git(&source, &["init", "-b", "main"]);
    let id = commit(&source, "file", "external object");
    fixture_git(
        &dir.0,
        &[
            "clone",
            "--shared",
            source.to_str().unwrap(),
            shared.to_str().unwrap(),
        ],
    );
    assert_eq!(
        history(&shared, Some(system_git())).await.err(),
        Some(Failure::Unsupported)
    );
    fixture_git(
        &dir.0,
        &[
            "clone",
            "--local",
            source.to_str().unwrap(),
            normal.to_str().unwrap(),
        ],
    );
    let object = Path::new(".git/objects").join(&id[..2]).join(&id[2..]);
    let committed = source.join(&object);
    let candidate = normal.join(object);
    let view = json(history(&normal, Some(system_git())).await.unwrap());
    assert_eq!(view["commits"][0]["id"], id);
    fs::remove_file(&candidate).unwrap();
    symlink(&committed, &candidate).unwrap();
    match history(&normal, Some(system_git())).await {
        Err(Failure::Failed) => {}
        Ok(History::Log { commits, .. }) if commits.is_empty() => {}
        _ => panic!("Git should not read a commit through a link to another repository"),
    }
    fs::remove_file(&candidate).unwrap();
    fs::copy(&committed, &candidate).unwrap();
    let restored = json(history(&normal, Some(system_git())).await.unwrap());
    assert_eq!(restored["commits"][0]["id"], id);
}

#[tokio::test]
async fn graph_worktree_identity_matches_real_git_across_roots_and_separate_metadata() {
    use super::graph_identity::Probe;

    let sandbox = TestDir::new();
    let main = sandbox.0.join("main");
    let first = sandbox.0.join("first");
    let second = sandbox.0.join("second");
    let alias = sandbox.0.join("alias");
    let separate = sandbox.0.join("separate");
    let metadata = sandbox.0.join("metadata");
    let unborn = sandbox.0.join("unborn");
    let unrelated = sandbox.0.join("unrelated");
    for folder in [&main, &separate, &unborn, &unrelated] {
        fs::create_dir(folder).unwrap();
    }
    fixture_git(&main, &["init", "-q", "-b", "main"]);
    fixture_git(&main, &["commit", "-qm", "initial", "--allow-empty"]);
    fixture_git(
        &main,
        &["worktree", "add", "-qb", "one", first.to_str().unwrap()],
    );
    fixture_git(
        &main,
        &["worktree", "add", "-qb", "two", second.to_str().unwrap()],
    );
    fs::create_dir(first.join("nested")).unwrap();
    symlink(&main, &alias).unwrap();
    fixture_git(
        &separate,
        &[
            "init",
            "-q",
            "--separate-git-dir",
            metadata.to_str().unwrap(),
        ],
    );
    fixture_git(&separate, &["commit", "-qm", "separate", "--allow-empty"]);
    fixture_git(&unborn, &["init", "-q"]);
    // Bare HEAD arguments can also refer to a filename when the branch is unborn.
    fs::write(unborn.join("HEAD"), "ordinary file").unwrap();

    let paths = [
        main.clone(),
        first.clone(),
        first.join("nested"),
        second.clone(),
        alias,
        separate,
        unborn,
        unrelated,
    ];
    let [body, one, nested, two, alias, separate, unborn, unrelated] = worker(move |context| {
        let probe = Probe::detect(Some(Path::new(GIT).parent().unwrap().as_os_str()));
        paths.map(|path| probe.identify(context, &path).unwrap())
    })
    .await;
    let body = body.unwrap();
    assert_eq!(body.common, main.join(".git"));
    assert_eq!(body.common, body.worktree);
    assert_eq!(alias, Some(body.clone()));

    let one = one.unwrap();
    let two = two.unwrap();
    assert_eq!(one.common, body.common);
    assert_eq!(two.common, body.common);
    assert_eq!(one.worktree, body.common.join("worktrees/first"));
    assert_eq!(two.worktree, body.common.join("worktrees/second"));
    assert_eq!(nested, Some(one));

    let separate = separate.unwrap();
    assert_eq!(separate.common, metadata);
    assert_eq!(separate.worktree, metadata);
    assert_eq!(unborn, None);
    assert_eq!(unrelated, None);
}

#[tokio::test]
async fn graph_worktree_identity_keeps_malformed_output_and_unlaunched_git_unknown() {
    use super::graph_identity::Probe;

    let sandbox = TestDir::new();
    let tool = sandbox.0.join("fake-git");
    fs::write(
        &tool,
        "#!/bin/sh\nprintf '/other/common\\nrelative\\n0000000000000000000000000000000000000000\\n'\n",
    )
    .unwrap();
    fs::set_permissions(&tool, fs::Permissions::from_mode(0o700)).unwrap();
    let cwd = sandbox.0.clone();
    assert_eq!(
        worker(move |context| {
            let malformed = Probe::fixture(tool).identify(context, &cwd);
            let missing = Probe::fixture(cwd.join("unlaunched")).identify(context, &cwd);
            (malformed, missing.is_err())
        })
        .await,
        (Err(Failure::Failed), true),
    );
}

#[tokio::test]
async fn graph_worktree_identity_distinguishes_corrupt_configuration_from_nonmembership() {
    use super::graph_identity::Probe;

    let sandbox = TestDir::new();
    let broken = sandbox.0.join("broken");
    let unrelated = sandbox.0.join("unrelated");
    fs::create_dir(&broken).unwrap();
    fs::create_dir(&unrelated).unwrap();
    fixture_git(&broken, &["init", "-q"]);
    fs::write(broken.join(".git/config"), b"[broken\n").unwrap();
    assert_eq!(
        worker(move |context| {
            let probe = Probe::fixture(PathBuf::from(GIT));
            (
                probe.identify(context, &broken),
                probe.identify(context, &unrelated),
            )
        })
        .await,
        (Err(Failure::Failed), Ok(None)),
    );
}

#[tokio::test]
async fn graph_worktree_identity_ignores_bare_and_metadata_only_directories() {
    use super::graph_identity::Probe;

    let sandbox = TestDir::new();
    let checkout = sandbox.0.join("checkout");
    let bare = sandbox.0.join("bare");
    fs::create_dir(&checkout).unwrap();
    fixture_git(&checkout, &["init", "-q"]);
    fixture_git(&checkout, &["commit", "-qm", "initial", "--allow-empty"]);
    fixture_git(
        &sandbox.0,
        &[
            "clone",
            "-q",
            "--bare",
            checkout.to_str().unwrap(),
            bare.to_str().unwrap(),
        ],
    );
    assert_eq!(
        worker(move |context| {
            let probe = Probe::fixture(PathBuf::from(GIT));
            [bare, checkout.join(".git")].map(|cwd| probe.identify(context, &cwd).unwrap())
        })
        .await,
        [None, None],
    );
}

#[tokio::test]
async fn graph_worktree_identity_preserves_a_literal_carriage_return_in_the_metadata_name() {
    graph_metadata_name("metadata\r").await;
}

#[tokio::test]
async fn graph_worktree_identity_preserves_a_literal_line_feed_in_the_metadata_name() {
    graph_metadata_name("metadata\n").await;
}

async fn graph_metadata_name(name: &str) {
    use super::graph_identity::Probe;

    let sandbox = TestDir::new();
    let checkout = sandbox.0.join("checkout");
    let metadata = sandbox.0.join(name);
    fs::create_dir(&checkout).unwrap();
    fixture_git(&checkout, &["init", "-q"]);
    fixture_git(&checkout, &["commit", "-qm", "initial", "--allow-empty"]);
    let dot = checkout.join(".git");
    fs::rename(&dot, &metadata).unwrap();
    symlink(&metadata, &dot).unwrap();
    let current = worker(move |context| {
        Probe::fixture(PathBuf::from(GIT))
            .identify(context, &checkout)
            .unwrap()
            .unwrap()
    })
    .await;
    assert_eq!(current.common, metadata);
    assert_eq!(current.worktree, metadata);
}

#[tokio::test]
async fn transfer_worktree_identity_accepts_unborn_head_without_changing_graph_identity() {
    use super::graph_identity::Probe;
    let sandbox = TestDir::new();
    let unborn = sandbox.0.join("unborn-transfer");
    let non_git = sandbox.0.join("non-git-transfer");
    fs::create_dir(&unborn).unwrap();
    fs::create_dir(&non_git).unwrap();
    fixture_git(&unborn, &["init", "-q"]);
    let (graph, transfer, non_git_result) = worker(move |context| {
        let probe = Probe::detect(Some(Path::new(GIT).parent().unwrap().as_os_str()));
        (
            probe.identify(context, &unborn).unwrap(),
            probe.identify_worktree(context, &unborn).unwrap(),
            probe.identify_worktree(context, &non_git).unwrap(),
        )
    })
    .await;
    assert_eq!(graph, None);
    assert!(transfer.is_some());
    assert_eq!(non_git_result, None);
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn worktree_checkout_existing_branch_keeps_fork_rejection_and_checks_ref_revision() {
    use super::{checkout, fork_preview};
    use sodashitsu_persist::file::{DirectoryPolicy, ParentDir};
    let sandbox = TestDir::new();
    let source = sandbox.0.join("project");
    let state = sandbox.0.join("state");
    fs::create_dir(&source).unwrap();
    fs::DirBuilder::new().mode(0o700).create(&state).unwrap();
    fixture_git(&source, &["init", "-qb", "main"]);
    let old = commit(&source, "tracked", "first");
    fixture_git(&source, &["branch", "existing"]);
    commit(&source, "tracked", "second");
    let target = worker(move |context| {
        let git = Tool::system(PathBuf::from(GIT));
        let cwd =
            ParentDir::open_with_policy(context, &source, DirectoryPolicy::project()).unwrap();
        let state_identity = ParentDir::open(context, &state).unwrap().identity();
        let preview = || {
            fork_preview::read(context, &cwd, &state, Some("existing"), 0, Some(&git))
                .unwrap()
                .ok()
                .unwrap()
                .checkout_revision
                .unwrap()
        };
        let revision = preview();
        let request = || checkout::Request {
            state_root: &state,
            state_identity,
            branch: "existing",
            revision: &revision,
        };
        let start = |spawn: sodashitsu_persist::file::DirectorySpawn<'_>| {
            spawn.launch().map_err(super::io_failure)
        };
        assert!(matches!(
            checkout::create(context, &cwd, request(), &git, |_| Ok(()), start).unwrap(),
            checkout::Effect::Rejected(checkout::Rejection::Checkout(
                checkout::CheckoutRejection::BranchExists
            ))
        ));
        fixture_git(&source, &["branch", "-f", "existing", "main"]);
        assert!(matches!(
            checkout::create_with_intent(context, &cwd, request(), &git, true, |_| Ok(()), start)
                .unwrap(),
            checkout::Effect::Rejected(checkout::Rejection::Checkout(
                checkout::CheckoutRejection::Changed
            ))
        ));
        fixture_git(&source, &["branch", "-f", "existing", &old]);
        let revision = preview();
        let checkout::Effect::Created(location) = checkout::create_with_intent(
            context,
            &cwd,
            checkout::Request {
                state_root: &state,
                state_identity,
                branch: "existing",
                revision: &revision,
            },
            &git,
            true,
            |_| Ok(()),
            start,
        )
        .unwrap() else {
            panic!("existing branch checkout should succeed");
        };
        assert_eq!(fixture_git(&location.path, &["rev-parse", "HEAD"]), old);
        assert_eq!(
            fixture_git(&location.path, &["branch", "--show-current"]),
            "existing"
        );
        location.path.clone()
    })
    .await;
    assert!(target.is_dir());
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn workspace_worktree_inventory_reads_real_unborn_and_linked_checkouts() {
    use super::worktree_management;
    use sodashitsu_persist::file::{DirectoryPolicy, ParentDir};
    let sandbox = TestDir::new();
    let source = sandbox.0.join("project");
    let state = sandbox.0.join("state");
    let linked = sandbox.0.join("linked");
    fs::create_dir(&source).unwrap();
    fs::create_dir(&state).unwrap();
    fixture_git(&source, &["init", "-qb", "main"]);
    let inspect = |source: PathBuf, state: PathBuf| async move {
        worker(move |context| {
            let cwd =
                ParentDir::open_with_policy(context, &source, DirectoryPolicy::project()).unwrap();
            worktree_management::inventory(
                context,
                &cwd,
                &state,
                0,
                &Tool::system(PathBuf::from(GIT)),
            )
            .unwrap()
        })
        .await
    };
    let unborn = inspect(source.clone(), state.clone()).await;
    assert_eq!(unborn.entries.len(), 1);
    assert_eq!(unborn.entries[0].branch.as_deref(), Some("main"));
    commit(&source, "tracked", "first");
    fixture_git(
        &source,
        &["worktree", "add", "-qb", "linked", linked.to_str().unwrap()],
    );
    let listed = inspect(source.clone(), state).await;
    assert_eq!(listed.entries.len(), 2);
    assert_eq!(listed.entries[1].branch.as_deref(), Some("linked"));
    assert_eq!(listed.entries[1].path, linked.to_str().unwrap());
    assert_ne!(listed.revision, unborn.revision);
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn workspace_worktree_remove_requires_clean_or_explicit_force() {
    use super::worktree_management::{self, RemoveEffect};
    use sodashitsu_persist::file::{DirectoryPolicy, ParentDir};
    let sandbox = TestDir::new();
    let source = sandbox.0.join("project");
    let state = sandbox.0.join("state");
    let linked = sandbox.0.join("linked");
    fs::create_dir(&source).unwrap();
    fs::create_dir(&state).unwrap();
    fixture_git(&source, &["init", "-qb", "main"]);
    commit(&source, "tracked", "base");
    fixture_git(
        &source,
        &["worktree", "add", "-qb", "linked", linked.to_str().unwrap()],
    );
    fs::write(linked.join("new-file"), b"not committed").unwrap();
    let dir = source.clone();
    let st = state.clone();
    let path = linked.clone();
    let dirty = worker(move |context| {
        let git = Tool::system(PathBuf::from(GIT));
        let cwd = ParentDir::open_with_policy(context, &dir, DirectoryPolicy::project()).unwrap();
        let revision = worktree_management::inventory(context, &cwd, &st, 0, &git)
            .unwrap()
            .revision;
        assert!(matches!(
            worktree_management::remove(
                context,
                &cwd,
                &st,
                &git,
                &dir,
                &revision,
                true,
                || true,
                |_| panic!("main worktree must not start Git")
            )
            .unwrap(),
            RemoveEffect::MainWorktree
        ));
        worktree_management::remove(
            context,
            &cwd,
            &st,
            &git,
            &path,
            &revision,
            false,
            || true,
            |spawn| spawn.launch().map_err(super::io_failure),
        )
        .unwrap()
    })
    .await;
    assert!(matches!(dirty, RemoveEffect::Dirty));
    assert!(linked.join("new-file").is_file());
    let dir = source.clone();
    let st = state.clone();
    let path = linked.clone();
    let removed = worker(move |context| {
        let git = Tool::system(PathBuf::from(GIT));
        let cwd = ParentDir::open_with_policy(context, &dir, DirectoryPolicy::project()).unwrap();
        let revision = worktree_management::inventory(context, &cwd, &st, 0, &git)
            .unwrap()
            .revision;
        worktree_management::remove(
            context,
            &cwd,
            &st,
            &git,
            &path,
            &revision,
            true,
            || true,
            |spawn| spawn.launch().map_err(super::io_failure),
        )
        .unwrap()
    })
    .await;
    assert!(matches!(removed, RemoveEffect::Removed));
    assert!(!linked.exists());
    assert!(source.join("tracked").exists());
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn workspace_worktree_remove_locked_requires_force() {
    use super::worktree_management::{self, RemoveEffect};
    use sodashitsu_persist::file::{DirectoryPolicy, ParentDir};
    let sandbox = TestDir::new();
    let source = sandbox.0.join("project");
    let state = sandbox.0.join("state");
    let linked = sandbox.0.join("linked");
    fs::create_dir(&source).unwrap();
    fs::create_dir(&state).unwrap();
    fixture_git(&source, &["init", "-qb", "main"]);
    commit(&source, "tracked", "base");
    fixture_git(
        &source,
        &["worktree", "add", "-qb", "linked", linked.to_str().unwrap()],
    );
    fixture_git(&source, &["worktree", "lock", linked.to_str().unwrap()]);
    let directory = source.clone();
    let state_dir = state.clone();
    let target = linked.clone();
    let locked = worker(move |context| {
        let git = Tool::system(PathBuf::from(GIT));
        let cwd =
            ParentDir::open_with_policy(context, &directory, DirectoryPolicy::project()).unwrap();
        let revision = worktree_management::inventory(context, &cwd, &state_dir, 0, &git)
            .unwrap()
            .revision;
        worktree_management::remove(
            context,
            &cwd,
            &state_dir,
            &git,
            &target,
            &revision,
            false,
            || true,
            |spawn| spawn.launch().map_err(super::io_failure),
        )
        .unwrap()
    })
    .await;
    assert!(matches!(locked, RemoveEffect::Locked));
    assert!(linked.exists());
    let directory = source.clone();
    let state_dir = state.clone();
    let target = linked.clone();
    let removed = worker(move |context| {
        let git = Tool::system(PathBuf::from(GIT));
        let cwd =
            ParentDir::open_with_policy(context, &directory, DirectoryPolicy::project()).unwrap();
        let revision = worktree_management::inventory(context, &cwd, &state_dir, 0, &git)
            .unwrap()
            .revision;
        worktree_management::remove(
            context,
            &cwd,
            &state_dir,
            &git,
            &target,
            &revision,
            true,
            || true,
            |spawn| spawn.launch().map_err(super::io_failure),
        )
        .unwrap()
    })
    .await;
    assert!(matches!(removed, RemoveEffect::Removed));
    assert!(!linked.exists());
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn workspace_worktree_remove_rejects_replaced_checkout_identity() {
    use super::worktree_management;
    use sodashitsu_persist::file::{DirectoryPolicy, ParentDir};
    let sandbox = TestDir::new();
    let source = sandbox.0.join("project");
    let state = sandbox.0.join("state");
    let linked = sandbox.0.join("linked");
    fs::create_dir(&source).unwrap();
    fs::create_dir(&state).unwrap();
    fixture_git(&source, &["init", "-qb", "main"]);
    commit(&source, "tracked", "base");
    fixture_git(
        &source,
        &["worktree", "add", "-qb", "linked", linked.to_str().unwrap()],
    );
    let dir = source.clone();
    let st = state.clone();
    let revision = worker(move |context| {
        let git = Tool::system(PathBuf::from(GIT));
        let cwd = ParentDir::open_with_policy(context, &dir, DirectoryPolicy::project()).unwrap();
        worktree_management::inventory(context, &cwd, &st, 0, &git)
            .unwrap()
            .revision
    })
    .await;
    fs::rename(&linked, sandbox.0.join("original")).unwrap();
    fs::create_dir(&linked).unwrap();
    fs::write(linked.join("unrelated"), b"keep").unwrap();
    let dir = source.clone();
    let st = state.clone();
    let target = linked.clone();
    let result = worker(move |context| {
        let git = Tool::system(PathBuf::from(GIT));
        let cwd = ParentDir::open_with_policy(context, &dir, DirectoryPolicy::project()).unwrap();
        worktree_management::remove(
            context,
            &cwd,
            &st,
            &git,
            &target,
            &revision,
            true,
            || true,
            |_| panic!("stale target must not start Git"),
        )
    })
    .await;
    assert!(matches!(result, Err(Failure::Changed)));
    assert_eq!(fs::read(linked.join("unrelated")).unwrap(), b"keep");
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn workspace_worktree_remove_does_not_read_or_remove_replacement_files_after_start() {
    use super::worktree_management::{self, RemoveEffect};
    use sodashitsu_persist::file::{DirectoryPolicy, ParentDir};
    let sandbox = TestDir::new();
    let source = sandbox.0.join("project");
    let state = sandbox.0.join("state");
    let linked = sandbox.0.join("linked");
    fs::create_dir(&source).unwrap();
    fs::create_dir(&state).unwrap();
    fixture_git(&source, &["init", "-qb", "main"]);
    commit(&source, "tracked", "base");
    fixture_git(
        &source,
        &["worktree", "add", "-qb", "linked", linked.to_str().unwrap()],
    );
    let dir = source.clone();
    let st = state.clone();
    let target = linked.clone();
    let saved = sandbox.0.join("saved");
    let outcome = worker(move |context| {
        let git = Tool::system(PathBuf::from(GIT));
        let cwd = ParentDir::open_with_policy(context, &dir, DirectoryPolicy::project()).unwrap();
        let revision = worktree_management::inventory(context, &cwd, &st, 0, &git)
            .unwrap()
            .revision;
        worktree_management::remove(
            context,
            &cwd,
            &st,
            &git,
            &target,
            &revision,
            true,
            || true,
            |spawn| {
                fs::rename(&target, &saved).unwrap();
                fs::create_dir(&target).unwrap();
                fs::write(target.join("unrelated"), b"keep").unwrap();
                spawn.launch().map_err(super::io_failure)
            },
        )
        .unwrap()
    })
    .await;
    assert!(matches!(outcome, RemoveEffect::Unknown));
    assert_eq!(fs::read(linked.join("unrelated")).unwrap(), b"keep");
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn worktree_remove_preserves_existing_sibling_registration() {
    use super::worktree_management::{self, RemoveEffect};
    use sodashitsu_persist::file::{DirectoryPolicy, ParentDir};
    let sandbox = TestDir::new();
    let source = sandbox.0.join("project");
    let state = sandbox.0.join("state");
    let selected = sandbox.0.join("selected");
    let sibling = sandbox.0.join("sibling");
    fs::create_dir(&source).unwrap();
    fs::create_dir(&state).unwrap();
    fixture_git(&source, &["init", "-qb", "main"]);
    commit(&source, "tracked", "base");
    fixture_git(
        &source,
        &[
            "worktree",
            "add",
            "-qb",
            "selected",
            selected.to_str().unwrap(),
        ],
    );
    fixture_git(
        &source,
        &[
            "worktree",
            "add",
            "-qb",
            "sibling",
            sibling.to_str().unwrap(),
        ],
    );
    let dir = source.clone();
    let st = state.clone();
    let target = selected.clone();
    let result = worker(move |context| {
        let git = Tool::system(PathBuf::from(GIT));
        let cwd = ParentDir::open_with_policy(context, &dir, DirectoryPolicy::project()).unwrap();
        let revision = worktree_management::inventory(context, &cwd, &st, 0, &git)
            .unwrap()
            .revision;
        worktree_management::remove(
            context,
            &cwd,
            &st,
            &git,
            &target,
            &revision,
            false,
            || true,
            |spawn| spawn.launch().map_err(super::io_failure),
        )
        .unwrap()
    })
    .await;
    assert!(matches!(result, RemoveEffect::Removed));
    assert!(!selected.exists());
    assert!(sibling.join("tracked").is_file());
    assert!(source.join(".git/worktrees").is_dir());
    assert_eq!(
        fixture_git(&sibling, &["branch", "--show-current"]),
        "sibling"
    );
}
