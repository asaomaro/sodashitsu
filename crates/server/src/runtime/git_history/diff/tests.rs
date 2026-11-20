use super::*;
use crate::runtime::git_history::tests::{GIT, TestDir, fixture_git, program};
use serde_json::{Value, json};
use sodashitsu_persist::operation::{OperationPool, Outcome};
use std::{fs, time::Duration};
use uuid::Uuid;

fn commit(root: &Path, file: &str, data: &[u8], subject: &str) -> String {
    if let Some(parent) = root.join(file).parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(root.join(file), data).unwrap();
    fixture_git(root, &["add", "--", file]);
    fixture_git(root, &["commit", "-m", subject]);
    fixture_git(root, &["rev-parse", "HEAD"])
}

async fn diff(root: &Path, oid: &str, path: Option<&str>) -> Result<Value> {
    let workspace = Uuid::new_v4();
    let wire =
        serde_json::to_vec(&json!({"workspace_id":workspace,"commit_id":oid,"path":path})).unwrap();
    let request = GitCommitDiffRequest::parse(&wire).unwrap();
    let root = root.to_owned();
    let op = OperationPool::new()
        .start(Duration::from_secs(5), move |context| {
            let tool = Tool::system(PathBuf::from(GIT));
            Ok(query(context, &root, Some(&tool), &request, |result| {
                let reply = result
                    .encode(workspace, request.commit_id().as_str())
                    .map_err(protocol_failure)?;
                Ok(serde_json::from_str(&reply).unwrap())
            }))
        })
        .unwrap();
    match op.wait().await {
        Outcome::Finished(Ok(result)) => result,
        other => panic!("{other:?}"),
    }
}

async fn scoped_diff(root: &Path, oid: &str, path: Option<&str>) -> Result<Value> {
    scoped_diff_with_tool(root, oid, path, Tool::system(PathBuf::from(GIT))).await
}

async fn scoped_diff_with_tool(
    root: &Path,
    oid: &str,
    path: Option<&str>,
    tool: Tool,
) -> Result<Value> {
    use crate::runtime::git_history::with_pinned_repository;
    let commit = GitObjectId::parse(oid).unwrap();
    let path = path.map(|file| FilePath::parse(file).unwrap());
    let root = root.to_owned();
    let op = OperationPool::new()
        .start(Duration::from_secs(5), move |context| {
            let result = sodashitsu_workspace_files::open_project(context, &root)
                .map_err(|_| Failure::Changed)
                .and_then(|project| {
                    with_pinned_repository(context, project, |repository| {
                        scoped_patch(context, repository, Some(&tool), &commit, path.as_ref())
                    })
                });
            Ok(result.map(|(diff, _)| diff.to_value()))
        })
        .unwrap();
    match op.wait().await {
        Outcome::Finished(Ok(result)) => result,
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn git_commit_diff_scoped_operator_requires_a_visible_commit_before_reading_the_patch() {
    let dir = TestDir::new();
    let root = &dir.0;
    let project = root.join("folder");
    fs::create_dir(&project).unwrap();
    let unknown = "a".repeat(40);
    assert_eq!(
        scoped_diff(&project, &unknown, None).await.unwrap(),
        json!({"status":"not_repository", "patch":""})
    );

    fixture_git(root, &["init", "-b", "main"]);
    fs::write(project.join("inside.txt"), b"initial inside").unwrap();
    fs::write(root.join("outside.txt"), b"initial adjacent").unwrap();
    fixture_git(root, &["add", "--", "folder/inside.txt", "outside.txt"]);
    fixture_git(root, &["commit", "-qm", "initial mixed"]);
    let initial = fixture_git(root, &["rev-parse", "HEAD"]);
    let outside = commit(root, "outside.txt", b"outside only", "outside only");
    fs::write(project.join("inside.txt"), b"updated inside").unwrap();
    fs::write(root.join("outside.txt"), b"updated adjacent contents").unwrap();
    fixture_git(root, &["add", "--", "folder/inside.txt", "outside.txt"]);
    fixture_git(root, &["commit", "-qm", "more mixed"]);
    let latest = fixture_git(root, &["rev-parse", "HEAD"]);

    for oid in [&initial, &latest] {
        let result = scoped_diff(&project, oid, None).await.unwrap();
        let ordinary = diff(&project, oid, None).await.unwrap();
        assert_eq!(result["status"], ordinary["status"]);
        assert_eq!(result["patch"], ordinary["patch"]);
        let patch = result["patch"].as_str().unwrap();
        assert!(patch.contains("inside.txt"));
        assert!(!patch.contains("outside.txt"));
        assert!(!patch.contains("adjacent"));
    }
    assert_eq!(
        scoped_diff(&project, &latest, Some("elsewhere.txt"))
            .await
            .unwrap(),
        json!({"status":"diff", "patch":""})
    );
    let missing = json!({"status":"commit_not_found", "patch":""});
    assert_eq!(
        scoped_diff(&project, &outside, None).await.unwrap(),
        missing
    );
    assert_eq!(
        scoped_diff(&project, &unknown, None).await.unwrap(),
        missing
    );
    assert_eq!(
        scoped_diff(&project, &outside, Some("inside.txt"))
            .await
            .unwrap(),
        missing
    );
    assert_eq!(
        diff(&project, &outside, None).await.unwrap()["status"],
        "diff"
    );
}

#[tokio::test]
async fn git_commit_diff_uses_the_first_parent_and_nearest_project_scope() {
    let dir = TestDir::new();
    let root = &dir.0;
    fixture_git(root, &["init", "-b", "main"]);
    let base = commit(root, "folder/inside.txt", b"first\n", "root");
    let out = commit(root, "outside.txt", b"NEVER-IN-FOLDER\n", "outside");
    fixture_git(root, &["switch", "-c", "topic"]);
    let topic = commit(root, "folder/inside.txt", b"updated\tvalue\n", "topic");
    fixture_git(root, &["switch", "main"]);
    commit(root, "another", b"second-branch\n", "main change");
    fixture_git(
        root,
        &["merge", "--no-ff", "-m", "merge the topic", "topic"],
    );
    let merge = fixture_git(root, &["rev-parse", "HEAD"]);
    let before = fs::read(root.join(".git/index")).unwrap();
    let part = root.join("folder");
    let root_patch = diff(root, &base, None).await.unwrap();
    assert!(
        root_patch["patch"]
            .as_str()
            .unwrap()
            .contains("a/folder/inside.txt")
    );
    let one = diff(&part, &merge, Some("inside.txt")).await.unwrap();
    let actual_parent = fixture_git(root, &["rev-parse", &format!("{merge}^1")]);
    let narrowed = fixture_git(
        root,
        &[
            "log",
            "--full-history",
            "--parents",
            "--topo-order",
            "--all",
            "--format=%H %P",
            "--",
            "folder",
        ],
    );
    let merge_line = narrowed
        .lines()
        .find(|line| line.starts_with(&merge))
        .unwrap();
    assert!(
        !merge_line
            .split_whitespace()
            .skip(1)
            .any(|id| id == actual_parent)
    );
    let observing_git = program(
        root,
        r#"#!/bin/sh
for arg in "$@"; do
    if [ "$arg" = show ]; then
        printf '%s\n' "$@" > ../observed-show-args
        break
    fi
done
exec /usr/bin/git "$@"
"#,
    );
    let held = scoped_diff_with_tool(
        &part,
        &merge,
        Some("inside.txt"),
        Tool::Fixture(observing_git),
    )
    .await
    .unwrap();
    assert_eq!(held["status"], one["status"]);
    assert_eq!(held["patch"], one["patch"]);
    let observed = fs::read_to_string(root.join("observed-show-args")).unwrap();
    let args: Vec<_> = observed.lines().collect();
    assert!(args.contains(&"--diff-merges=first-parent"));
    assert!(args.ends_with(&[merge.as_str(), "--", "folder/inside.txt"]));
    let patch = one["patch"].as_str().unwrap();
    assert!(patch.contains("diff --git a/inside.txt b/inside.txt"));
    assert!(patch.contains("-first\n+updated\tvalue\n"));
    assert!(!patch.contains("second-branch"));
    assert_eq!(diff(&part, &out, None).await.unwrap()["patch"], "");
    assert_eq!(diff(&part, &topic, None).await.unwrap()["patch"], patch);
    assert_eq!(
        diff(&part, &out, Some("outside.txt")).await.unwrap()["patch"],
        ""
    );
    assert_eq!(
        diff(root, &merge, Some("folder")).await,
        Err(Failure::NotFile)
    );
    assert_eq!(fs::read(root.join(".git/index")).unwrap(), before);
    assert_eq!(fixture_git(root, &["rev-parse", "HEAD"]), merge);
}

#[tokio::test]
async fn git_commit_diff_distinguishes_empty_absent_wrong_type_and_object_format() {
    let dir = TestDir::new();
    let root = &dir.0;
    let absent = "0".repeat(64);
    assert_eq!(
        diff(root, &absent, None).await.unwrap()["status"],
        "not_repository"
    );
    fixture_git(root, &["init", "--object-format=sha256", "-b", "main"]);
    fixture_git(root, &["commit", "--allow-empty", "-m", "empty"]);
    let empty = fixture_git(root, &["rev-parse", "HEAD"]);
    assert_eq!(empty.len(), 64);
    let idle = diff(root, &empty, None).await.unwrap();
    assert_eq!(idle["status"], "diff");
    assert_eq!(idle["patch"], "");
    assert_eq!(
        diff(root, &empty[..40], None).await.unwrap()["status"],
        "commit_not_found"
    );
    assert_eq!(
        diff(root, &absent, None).await.unwrap()["status"],
        "commit_not_found"
    );
    let binary = commit(root, "binary", b"binary\0data\x1b\xff", "binary");
    let view = diff(root, &binary, Some("binary")).await.unwrap();
    assert!(view["patch"].as_str().unwrap().contains("Binary files"));
    assert!(!view["patch"].as_str().unwrap().contains("binary\0data"));
    let blob = fixture_git(root, &["rev-parse", "HEAD:binary"]);
    let tree = fixture_git(root, &["rev-parse", "HEAD^{tree}"]);
    fixture_git(root, &["tag", "-a", "-m", "fixture", "tag"]);
    let tag = fixture_git(root, &["rev-parse", "tag"]);
    for id in [blob, tree, tag] {
        assert_eq!(diff(root, &id, None).await.unwrap()["status"], "not_commit");
    }
    fixture_git(root, &["rm", "--", "binary"]);
    fixture_git(root, &["commit", "-m", "deleted"]);
    let deleted = fixture_git(root, &["rev-parse", "HEAD"]);
    let view = diff(root, &deleted, Some("binary")).await.unwrap();
    assert!(
        view["patch"]
            .as_str()
            .unwrap()
            .contains("deleted file mode")
    );
}

#[tokio::test]
async fn git_commit_diff_treats_committed_symlinks_as_content_and_disables_local_diff_programs() {
    let dir = TestDir::new();
    let root = &dir.0;
    fixture_git(root, &["init", "-b", "main"]);
    let outside = root.join("untracked-secret");
    fs::write(&outside, "OUTSIDE SYMLINK BODY").unwrap();
    std::os::unix::fs::symlink(outside.file_name().unwrap(), root.join("linked")).unwrap();
    fixture_git(root, &["add", "--", "linked"]);
    fixture_git(root, &["commit", "-m", "link"]);
    let id = fixture_git(root, &["rev-parse", "HEAD"]);
    let command = root.join("external-diff");
    let marker = root.join("unexpected invocation");
    fs::write(
        &command,
        format!("#!/bin/sh\n/usr/bin/touch '{}'\n", marker.display()),
    )
    .unwrap();
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(&command, fs::Permissions::from_mode(0o700)).unwrap();
    fixture_git(
        root,
        &["config", "diff.external", command.to_str().unwrap()],
    );
    let view = diff(root, &id, Some("linked")).await.unwrap();
    let patch = view["patch"].as_str().unwrap();
    assert!(patch.contains("+untracked-secret"));
    assert!(!patch.contains("OUTSIDE SYMLINK BODY") && !marker.exists());
}

#[tokio::test]
async fn git_commit_diff_object_probe_input_rejects_excess_and_record_injection() {
    let job = OperationPool::new()
        .start(Duration::from_secs(2), |context| {
            assert!(matches!(
                stdin(context, &[vec![b'a'; PROBE_BYTES]]),
                Err(Failure::Limit)
            ));
            assert!(matches!(
                stdin(context, &[b"query\nother".to_vec()]),
                Err(Failure::Limit)
            ));
            Ok(())
        })
        .unwrap();
    assert!(matches!(job.wait().await, Outcome::Finished(Ok(()))));
}

#[tokio::test]
async fn git_commit_diff_rejects_gitlinks_even_without_their_referenced_objects() {
    let dir = TestDir::new();
    let root = &dir.0;
    fixture_git(root, &["init", "-b", "main"]);
    let foreign = "2".repeat(40);
    let cache = format!("160000,{foreign},module");
    fixture_git(root, &["update-index", "--add", "--cacheinfo", &cache]);
    fixture_git(root, &["commit", "-m", "gitlink with no local object"]);
    let first = fixture_git(root, &["rev-parse", "HEAD"]);
    let record = fixture_git(root, &["ls-tree", "HEAD", "--", "module"]);
    assert!(record.starts_with("160000 commit "));
    assert_eq!(
        diff(root, &first, Some("module")).await,
        Err(Failure::NotFile)
    );

    fixture_git(root, &["update-index", "--force-remove", "--", "module"]);
    let replaced = commit(root, "module", b"ordinary file\n", "replace the gitlink");
    assert_eq!(
        diff(root, &replaced, Some("module")).await,
        Err(Failure::NotFile)
    );
}

#[tokio::test]
async fn git_commit_diff_requires_the_real_parent_in_a_shallow_clone() {
    let base = TestDir::new();
    let source = base.0.join("source");
    let shallow = base.0.join("shallow");
    fs::create_dir(&source).unwrap();
    fixture_git(&source, &["init", "-b", "main"]);
    commit(&source, "file", b"before\n", "first");
    let current = commit(&source, "file", b"after\n", "second");
    fixture_git(
        &base.0,
        &[
            "clone",
            "--depth=1",
            "--no-local",
            source.to_str().unwrap(),
            shallow.to_str().unwrap(),
        ],
    );
    assert!(shallow.join(".git/shallow").is_file());
    for path in [None, Some("file"), Some("absent")] {
        assert_eq!(diff(&shallow, &current, path).await, Err(Failure::Failed));
    }
}

#[tokio::test]
async fn git_commit_diff_uses_the_recorded_parent_despite_local_grafts() {
    let base = TestDir::new();
    let root = &base.0;
    fixture_git(root, &["init", "-b", "main"]);
    let older = commit(root, "file", b"older\n", "oldest");
    commit(root, "file", b"before\n", "true parent");
    let current = commit(root, "file", b"after\n", "current");
    fs::write(
        root.join(".git/info/grafts"),
        format!("{current} {older}\n"),
    )
    .unwrap();
    for path in [None, Some("file")] {
        let result = diff(root, &current, path).await.unwrap();
        let patch = result["patch"].as_str().unwrap();
        assert!(patch.contains("-before\n+after\n"), "{patch}");
        assert!(!patch.contains("-older\n"));
    }
}

#[tokio::test]
async fn git_commit_diff_does_not_hide_committed_gitlinks_under_local_diff_settings() {
    let base = TestDir::new();
    let root = &base.0;
    fixture_git(root, &["init", "-b", "main"]);
    let old = "1".repeat(40);
    let new = "2".repeat(40);
    for object in [&old, &new] {
        let cache = format!("160000,{object},module");
        fixture_git(root, &["update-index", "--add", "--cacheinfo", &cache]);
        fixture_git(root, &["commit", "-m", "record the gitlink"]);
    }
    fixture_git(root, &["config", "diff.ignoreSubmodules", "all"]);
    let head = fixture_git(root, &["rev-parse", "HEAD"]);
    let result = diff(root, &head, None).await.unwrap();
    let patch = result["patch"].as_str().unwrap();
    assert!(
        patch.contains(&format!("-Subproject commit {old}\n")),
        "{patch}"
    );
    assert!(
        patch.contains(&format!("+Subproject commit {new}\n")),
        "{patch}"
    );
    assert_eq!(
        diff(root, &head, Some("module")).await,
        Err(Failure::NotFile)
    );
}
