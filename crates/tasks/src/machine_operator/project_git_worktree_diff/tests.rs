use super::*;
use sodashitsu_protocol::{git_diff::Patch, git_history::GIT_BYTES};

fn id(value: u8) -> Id {
    Id::parse(&format!("3aca9f7e-b179-4c0f-b9b7-5c3bc09b6e{value:02x}")).unwrap()
}

fn request(mode: GitDiffMode, path: Option<FilePath>) -> Request {
    Request {
        query: Query {
            workspace_id: id(1),
            request_id: id(2),
            run_id: id(3),
            read_id: id(4),
            mode,
            path,
        },
        claim: Claim::new([0x22; 32]).unwrap(),
    }
}

#[test]
fn worktree_diff_accepts_the_full_file_budget_and_refuses_ambiguous_requests() {
    let path = FilePath::parse(&"\"".repeat(files::limits::PATH_BYTES)).unwrap();
    let sent = request(GitDiffMode::Staged, Some(path));
    let encoded = sent.encode().unwrap();
    assert!(encoded.len() > super::super::REQUEST_BYTES);
    assert!(Request::parse(encoded.as_bytes()).unwrap().query == sent.query);
    let sent = request(GitDiffMode::Staged, None);
    let mut value: Value = serde_json::from_str(&sent.encode().unwrap()).unwrap();
    for (key, invalid) in [
        ("mode", json!("--no-index")),
        ("path", json!("../outside")),
        ("path", json!(".git/config")),
        ("path", json!("")),
        ("args", json!(["--name-only"])),
    ] {
        let mut malformed = value.clone();
        malformed[key] = invalid;
        assert!(Request::parse(malformed.to_string().as_bytes()).is_err());
    }
    value.as_object_mut().unwrap().remove("path");
    assert!(Request::parse(value.to_string().as_bytes()).is_err());
    let mut duplicate = sent.encode().unwrap();
    duplicate.pop();
    duplicate.push_str(",\"mode\":\"unstaged\"}");
    assert!(Request::parse(duplicate.as_bytes()).is_err());
    assert!(Request::parse(&vec![b' '; REQUEST_BYTES + 1]).is_err());
}

#[test]
fn worktree_diff_correlates_scope_mode_and_path_and_validates_patch_text() {
    let path = FilePath::parse("notes.md").unwrap();
    let sent = request(GitDiffMode::Unstaged, Some(path));
    let patch = Patch::parse(b"new\x1b\n").unwrap();
    let reply = Reply::new(sent.query.clone(), WorktreeDiff::Untracked(patch)).unwrap();
    let encoded = reply.encode_for(&sent).unwrap();
    assert!(!encoded.contains("claim"));
    assert_eq!(
        Reply::parse_for(&sent, encoded.as_bytes()).unwrap().diff(),
        reply.diff()
    );
    let value: Value = serde_json::from_str(&encoded).unwrap();
    for (key, foreign) in [
        ("workspace_id", json!(id(5))),
        ("request_id", json!(id(5))),
        ("run_id", json!(id(5))),
        ("read_id", json!(id(5))),
        ("mode", json!("staged")),
        ("path", json!("other.md")),
        ("claim", json!("extra")),
    ] {
        let mut malformed = value.clone();
        malformed[key] = foreign;
        assert!(Reply::parse_for(&sent, malformed.to_string().as_bytes()).is_err());
    }
    for result in [
        json!({"status":"untracked","patch":"a\u{001b}[7m"}),
        json!({"status":"not_repository","patch":"unexpected"}),
        json!({"status":"diff","patch":4}),
    ] {
        let mut malformed = value.clone();
        malformed["result"] = result;
        assert!(Reply::parse_for(&sent, malformed.to_string().as_bytes()).is_err());
    }
    let all = request(GitDiffMode::Unstaged, None);
    assert!(
        Reply::new(
            all.query,
            WorktreeDiff::Untracked(Patch::parse(b"new").unwrap())
        )
        .is_err()
    );
}

#[test]
fn worktree_diff_separates_a_clean_tree_from_no_repository_and_accepts_normalized_text() {
    let sent = request(GitDiffMode::Staged, None);
    let expanded = Patch::parse(&vec![0xff; GIT_BYTES / 2]).unwrap();
    assert!(expanded.as_str().len() > GIT_BYTES);
    for value in [
        WorktreeDiff::Diff(expanded),
        WorktreeDiff::Diff(Patch::parse(b"").unwrap()),
        WorktreeDiff::NotRepository,
    ] {
        let reply = Reply::new(sent.query.clone(), value).unwrap();
        let encoded = reply.encode_for(&sent).unwrap();
        assert_eq!(
            Reply::parse_for(&sent, encoded.as_bytes()).unwrap().diff(),
            reply.diff()
        );
    }
}
