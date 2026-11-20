use super::*;
use sodashitsu_protocol::git_diff::Patch;

fn selected(commit: char, path: Option<&str>) -> Selection {
    Selection {
        commit_id: GitObjectId::parse(&String::from(commit).repeat(40)).unwrap(),
        path: path.map(|file| FilePath::parse(file).unwrap()),
    }
}

#[test]
fn request_requires_full_id_and_one_relative_file_within_the_frame_budget() {
    let selection = Selection {
        commit_id: GitObjectId::parse(&"a".repeat(64)).unwrap(),
        path: Some(FilePath::parse(&"\"".repeat(limits::PATH_BYTES)).unwrap()),
    };
    let encoded = selection.encode_request().unwrap();
    assert!(encoded.len() > 4 * 1024 && encoded.len() <= REQUEST_LINE_BYTES);
    assert_eq!(parse_request(&encoded), Some(selection));
    let good = selected('a', None).encode_request().unwrap();
    assert!(parse_request(&good).is_some());
    for bytes in [
        &b"{\"version\":1,\"commit_id\":\"HEAD\",\"path\":null}\n"[..],
        b"{\"version\":1,\"commit_id\":\"aaa\",\"path\":null}\n",
        b"{\"version\":1,\"commit_id\":\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\",\"path\":\"../outside\"}\n",
        b"{\"version\":1,\"commit_id\":\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\",\"mode\":\"unstaged\",\"path\":null}\n",
        b"{\"version\":1,\"commit_id\":\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\",\"path\":null,\"path\":null}\n",
    ] {
        assert!(parse_request(bytes).is_none());
    }
    let mut two = good.clone();
    two.extend(&good);
    assert!(parse_request(&two).is_none());
    let mut oversized = vec![b' '; REQUEST_LINE_BYTES];
    oversized.extend(good);
    assert!(parse_request(&oversized).is_none());
}

#[test]
fn response_must_echo_both_the_commit_and_relative_file() {
    let selected_file = selected('a', Some("src/lib.rs"));
    for diff in [
        CommitDiff::NotRepository,
        CommitDiff::CommitNotFound,
        CommitDiff::Diff(Patch::parse(b"").unwrap()),
        CommitDiff::Diff(Patch::parse(b"+selected line\n").unwrap()),
    ] {
        let line = selected_file.encode_reply(&diff).unwrap();
        assert_eq!(
            selected_file.parse_reply(&line).unwrap().to_value(),
            diff.to_value()
        );
        assert!(
            selected('b', Some("src/lib.rs"))
                .parse_reply(&line)
                .is_none()
        );
        assert!(selected('a', None).parse_reply(&line).is_none());
    }
    assert!(selected_file.encode_reply(&CommitDiff::NotCommit).is_none());
    let mut invalid = selected_file.value();
    invalid["result"] = json!({"status":"not_commit","patch":""});
    let rejected = encode(&invalid, REPLY_LIMITS).unwrap();
    assert!(selected_file.parse_reply(&rejected).is_none());
    invalid["result"] = json!({"status":"diff","patch":"\u{1b}"});
    let rejected = encode(&invalid, REPLY_LIMITS).unwrap();
    assert!(selected_file.parse_reply(&rejected).is_none());

    let line = selected_file
        .encode_reply(&CommitDiff::CommitNotFound)
        .unwrap();
    let mut two = line.clone();
    two.extend_from_slice(&line);
    assert!(selected_file.parse_reply(&two).is_none());
    assert!(selected_file.parse_reply(&line[..line.len() - 1]).is_none());
    let mut oversized = vec![b' '; REPLY_LINE_BYTES];
    oversized.extend(line);
    assert!(selected_file.parse_reply(&oversized).is_none());
}
