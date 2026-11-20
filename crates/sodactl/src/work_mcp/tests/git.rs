use super::*;
use crate::project_read::GitObservation;
use sodashitsu_workspace_files::GitDiffMode;

#[test]
fn calls_validate_the_selected_action_and_reuse_cli_types() {
    let sha1 = "1".repeat(40);
    let sha256 = "a".repeat(64);
    let valid = [
        json!({"operation":"git","action":"status"}),
        json!({"operation":"git","action":"history"}),
        json!({"operation":"git","action":"diff"}),
        json!({"operation":"git","action":"diff","staged":false,"path":"one/file"}),
        json!({"operation":"git","action":"diff","staged":true,"path":"--staged"}),
        json!({"operation":"git","action":"show","commit_id":sha1}),
        json!({"operation":"git","action":"show","commit_id":sha256,"path":"one/file"}),
    ];
    let invalid = [
        json!({"operation":"git","action":"status","path":"file"}),
        json!({"operation":"git","action":"history","claim":"other"}),
        json!({"operation":"git","action":"status","machine_id":"other"}),
        json!({"operation":"git","action":"cancel","exec_id":EXEC_ID}),
        json!({"operation":"git","action":"diff","path":null}),
        json!({"operation":"git","action":"diff","path":""}),
        json!({"operation":"git","action":"diff","path":"../file"}),
        json!({"operation":"git","action":"diff","path":"/file"}),
        json!({"operation":"git","action":"diff","staged":"true"}),
        json!({"operation":"git","action":"show"}),
        json!({"operation":"git","action":"show","commit_id":"deadbeef"}),
        json!({"operation":"git","action":"show","commit_id":sha1,"staged":true}),
        json!({"operation":"git","action":"show","commit_id":sha1,"path":null}),
    ];
    let mut messages = vec![
        initialize(json!(0), PROTOCOL),
        notice("notifications/initialized"),
    ];
    messages.extend(
        valid
            .iter()
            .chain(&invalid)
            .cloned()
            .enumerate()
            .map(|(index, arguments)| tool_call((index + 1) as i64, "remote_work", arguments)),
    );
    let mut called = 0;
    let replies = tool_exchange(messages, |input| {
        let tool::Input::Git(query) = input else {
            panic!("expected Git observation");
        };
        let response = match (called, query) {
            (0, GitObservation::Status) => json!({"status":"not_repository","files":[]}),
            (1, GitObservation::History) => {
                json!({"status":"history","truncated":true,"commits":[]})
            }
            (2..=4, GitObservation::WorktreeDiff(selection)) => {
                let (mode, path) = match called {
                    2 => (GitDiffMode::Unstaged, None),
                    3 => (GitDiffMode::Unstaged, Some("one/file")),
                    _ => (GitDiffMode::Staged, Some("--staged")),
                };
                assert_eq!(selection.mode, mode);
                assert_eq!(selection.path.as_ref().map(|path| path.as_str()), path);
                json!({"mode":mode,"path":path,"status":"diff","patch":""})
            }
            (5..=6, GitObservation::CommitDiff(selection)) => {
                let (oid, path) = if called == 5 {
                    (&sha1, None)
                } else {
                    (&sha256, Some("one/file"))
                };
                assert_eq!(selection.commit_id.as_str(), oid);
                assert_eq!(selection.path.as_ref().map(|path| path.as_str()), path);
                json!({"commit_id":oid,"path":path,"status":"commit_not_found","patch":""})
            }
            _ => panic!("unexpected Git request {}", called),
        };
        called += 1;
        (response, false)
    });
    assert_eq!(called, valid.len());
    assert_eq!(replies.len(), 1 + valid.len() + invalid.len());
    for (index, frame) in replies[1..].iter().enumerate() {
        assert_eq!(frame["id"], index + 1);
        let invalid = index >= valid.len();
        assert_eq!(frame["result"]["isError"], invalid);
        if invalid {
            assert_eq!(tool_value(frame), json!({"error":"invalid_arguments"}));
        }
    }
    assert_eq!(tool_value(&replies[1])["status"], "not_repository");
    assert_eq!(tool_value(&replies[2])["truncated"], true);
    assert_eq!(tool_value(&replies[3])["patch"], "");
    assert_eq!(tool_value(&replies[6])["status"], "commit_not_found");
}

#[test]
fn mcp_wraps_a_large_valid_git_diff_in_one_response() {
    use sodashitsu_protocol::{
        git_diff::{CommitDiff, Patch},
        git_history::{GIT_BYTES, REPLY_BYTES},
    };
    use sodashitsu_workspace_files::{GitObjectId, pane_git_commit_diff::Selection};

    // Git normalizes each non-UTF-8 byte to a three-byte replacement
    // character. The remaining bytes add escaping in both JSON layers.
    let mut raw = vec![0xff; GIT_BYTES * 9 / 10];
    let escaped = b"\"\\\n".repeat((GIT_BYTES - raw.len()) / 3);
    raw.extend_from_slice(&escaped);
    let commit_id = "f".repeat(40);
    let selection = Selection {
        commit_id: GitObjectId::parse(&commit_id).unwrap(),
        path: None,
    };
    let patch = Patch::parse(&raw).unwrap();
    let encoded = selection.encode_reply(&CommitDiff::Diff(patch)).unwrap();
    assert!((REPLY_BYTES * 95 / 100..REPLY_BYTES).contains(&encoded.len()));
    let mut expected = selection.parse_reply(&encoded).unwrap().to_value();
    expected["commit_id"] = json!(commit_id);
    expected["path"] = Value::Null;
    let replies = tool_exchange(
        vec![
            initialize(json!(1), PROTOCOL),
            notice("notifications/initialized"),
            tool_call(
                2,
                "remote_work",
                json!({"operation":"git","action":"show","commit_id":commit_id}),
            ),
        ],
        |input| {
            assert!(
                matches!(input, tool::Input::Git(GitObservation::CommitDiff(actual)) if actual == selection)
            );
            (expected.clone(), false)
        },
    );
    assert_eq!(replies.len(), 2);
    assert_eq!(replies[1]["id"], 2);
    let size = replies[1].to_string().len();
    assert!((REPLY_BYTES..OUTPUT_BYTES).contains(&size), "{size}");
    assert_eq!(tool_value(&replies[1]), expected);
    assert_eq!(expected["patch"], String::from_utf8_lossy(&raw).as_ref());
}
