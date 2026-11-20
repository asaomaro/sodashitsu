use super::*;
use crate::Id;
use sodashitsu_protocol::git_diff::Patch;

fn id(suffix: u8) -> Id {
    Id::parse(&format!("3aca9f7e-b179-4c0f-b9b7-5c3bc09b6e{suffix:02x}")).unwrap()
}

fn request(width: usize, path: Option<&str>) -> Request {
    Request {
        query: Query {
            scope: project_git_status::Query {
                workspace_id: id(1),
                request_id: id(2),
                run_id: id(3),
                read_id: id(4),
            },
            commit_id: GitObjectId::parse(&"a".repeat(width)).unwrap(),
            path: path.map(|name| FilePath::parse(name).unwrap()),
        },
        claim: Claim::new([42; 32]).unwrap(),
    }
}

#[test]
fn request_requires_a_complete_commit_id_and_one_relative_file_or_null() {
    for (width, path) in [(40, None), (64, Some("src/rust \"module\".rs"))] {
        let input = request(width, path);
        let encoded = input.encode().unwrap();
        let parsed = Request::parse(encoded.as_bytes()).unwrap();
        assert!(parsed.query == input.query);
        let mut json: Value = serde_json::from_str(&encoded).unwrap();
        for commit_id in ["HEAD", "main", "1234abcd", "abc..def", &"A".repeat(40)] {
            json["commit_id"] = serde_json::json!(commit_id);
            assert!(Request::parse(json.to_string().as_bytes()).is_err());
        }
        json["commit_id"] = serde_json::json!(input.query.commit_id);
        for path in ["", "../outside", "src/../../secret", "/root", ".git/config"] {
            json["path"] = serde_json::json!(path);
            assert!(Request::parse(json.to_string().as_bytes()).is_err());
        }
        json["path"] = Value::Null;
        json["other"] = serde_json::json!(true);
        assert!(Request::parse(json.to_string().as_bytes()).is_err());
    }
    assert!(Request::parse(&vec![b' '; REQUEST_BYTES + 1]).is_err());
}

#[test]
fn reply_is_correlated_and_never_discloses_an_object_type() {
    let request = request(40, Some("src/project.rs"));
    for value in [
        CommitDiff::NotRepository,
        CommitDiff::CommitNotFound,
        CommitDiff::Diff(Patch::parse(b"").unwrap()),
        CommitDiff::Diff(Patch::parse(b"+fixture patch\x1b\n").unwrap()),
    ] {
        let expected = value.to_value();
        let reply = Reply::new(request.query.clone(), value)
            .unwrap()
            .encode_for(&request)
            .unwrap();
        let parsed = Reply::parse_for(&request, reply.as_bytes()).unwrap();
        assert_eq!(parsed.diff().to_value(), expected);

        let document: Value = serde_json::from_str(&reply).unwrap();
        assert!(document.get("claim").is_none());
        for field in ["workspace_id", "request_id", "run_id", "read_id"] {
            let mut mismatched = document.clone();
            mismatched[field] = serde_json::json!(id(6));
            assert!(Reply::parse_for(&request, mismatched.to_string().as_bytes()).is_err());
        }
        for (field, replacement) in [
            ("commit_id", serde_json::json!("b".repeat(40))),
            ("path", Value::Null),
            (
                "result",
                serde_json::json!({"status":"not_commit","patch":""}),
            ),
            (
                "result",
                serde_json::json!({"status":"not_repository","patch":"contents"}),
            ),
            (
                "result",
                serde_json::json!({"status":"diff","patch":"\u{1b}"}),
            ),
        ] {
            let mut changed = document.clone();
            changed[field] = replacement;
            assert!(Reply::parse_for(&request, changed.to_string().as_bytes()).is_err());
        }
    }
    assert!(Reply::new(request.query.clone(), CommitDiff::NotCommit).is_err());
    assert!(Reply::parse_for(&request, &vec![b' '; REPLY_BYTES + 1]).is_err());
}

#[test]
fn normalized_patch_can_exceed_the_raw_git_output_limit_within_the_wire_limit() {
    use sodashitsu_protocol::git_history::GIT_BYTES;

    let request = request(64, None);
    let raw = vec![0xff; GIT_BYTES / 2];
    let patch = Patch::parse(&raw).unwrap();
    let reply = Reply::new(request.query.clone(), CommitDiff::Diff(patch))
        .unwrap()
        .encode_for(&request)
        .unwrap();
    assert!((GIT_BYTES + 1..REPLY_BYTES).contains(&reply.len()));
    let parsed = Reply::parse_for(&request, reply.as_bytes()).unwrap();
    let value = parsed.diff().to_value();
    let text = value["patch"].as_str().unwrap();
    assert_eq!(text.len(), raw.len() * '\u{fffd}'.len_utf8());
    assert!(text.chars().all(|character| character == '\u{fffd}'));
}
