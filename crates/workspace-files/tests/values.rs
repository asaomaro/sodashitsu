use serde_json::{Value, json};
use sodashitsu_workspace_files::*;
const ID: &str = "550e8400-e29b-41d4-a716-446655440000";
fn status() -> Value {
    json!({"document_id":ID,"path":"a.txt","state":"idle","effect":"none","cleanup_incomplete":false,"error":null,"version":null})
}
#[test]
fn six_requests_round_trip_exact_current_fields() {
    let requests = [
        (json!({"workspace_id":ID}), 0),
        (json!({"scope_id":ID,"path":""}), 1),
        (json!({"scope_id":ID,"path":"dir/a.txt"}), 2),
        (
            json!({"scope_id":ID,"path":"","query":"日本語","mode":"text","case_sensitive":false}),
            3,
        ),
        (json!({"document_id":ID,"text":"\u{feff}line\r\n"}), 4),
        (json!({"document_id":ID}), 5),
    ];
    for (value, kind) in requests {
        let bytes = serde_json::to_vec(&value).unwrap();
        let result = match kind {
            0 => ScopeRequest::parse(&bytes).unwrap().encode(),
            1 => ListRequest::parse(&bytes).unwrap().encode(),
            2 => ReadRequest::parse(&bytes).unwrap().encode(),
            3 => SearchRequest::parse(&bytes).unwrap().encode(),
            4 => SaveRequest::parse(&bytes).unwrap().encode(),
            _ => StatusRequest::parse(&bytes).unwrap().encode(),
        }
        .unwrap();
        assert_eq!(serde_json::from_slice::<Value>(&result).unwrap(), value);
    }
}
#[test]
fn duplicate_unknown_missing_and_wrong_types_are_rejected() {
    assert!(
        ScopeRequest::parse(
            format!("{{\"workspace_id\":\"{ID}\",\"workspace_id\":\"{ID}\"}}").as_bytes()
        )
        .is_err()
    );
    for value in [
        json!({"workspace_id":ID,"old":true}),
        json!({"workspaceId":ID}),
        json!({}),
        json!({"workspace_id":3}),
    ] {
        assert!(ScopeRequest::from_value(value).is_err());
    }
    assert!(
        SearchRequest::from_value(json!({"scope_id":ID,"path":"","query":"x","mode":"text"}))
            .is_err()
    );
    assert!(
        SearchRequest::from_value(
            json!({"scope_id":ID,"path":"","query":"x","mode":"grep","case_sensitive":false})
        )
        .is_err()
    );
}
#[test]
fn ids_are_canonical_non_nil_uuid() {
    for invalid in [
        "00000000-0000-0000-0000-000000000000",
        "550E8400-E29B-41D4-A716-446655440000",
        "550e8400e29b41d4a716446655440000",
        "550e8400",
    ] {
        assert!(Id::parse(invalid).is_err());
    }
    assert_eq!(Id::parse(ID).unwrap().to_string(), ID);
}
#[test]
fn paths_have_explicit_root_and_file_forms_and_exclude_management_names() {
    assert!(RelativePath::parse("").unwrap().is_root());
    assert!(FilePath::parse("").is_err());
    for p in [
        "/a",
        "a/",
        "a//b",
        "a/../b",
        "./a",
        "a\\b",
        "a:b",
        ".git/config",
        "a/.GiT/x",
        ".soda-tmp-user/file",
        "a\nfile",
        "a\0file",
    ] {
        assert!(FilePath::parse(p).is_err(), "{p:?}");
    }
    assert!(RelativePath::parse(&vec!["a"; 64].join("/")).is_ok());
    assert!(RelativePath::parse(&vec!["a"; 65].join("/")).is_err());
    assert!(FilePath::parse(&"x".repeat(4096)).is_ok());
    assert!(FilePath::parse(&"x".repeat(4097)).is_err());
    assert!(Name::parse("dir/file").is_err());
    assert!(Name::parse("x").is_ok());
}
#[test]
fn text_query_snippet_and_expiry_limits_use_bytes_without_normalization() {
    let text = Text::parse("\u{feff}日本語\r\n").unwrap();
    assert_eq!(text.as_str(), "\u{feff}日本語\r\n");
    assert!(!format!("{text:?}").contains("日本語"));
    assert!(Text::parse("").is_ok());
    assert!(Text::parse("a\0b").is_err());
    assert!(Text::parse(&"x".repeat(limits::TEXT_BYTES + 1)).is_err());
    assert!(Query::parse("").is_err());
    assert!(Query::parse(&"é".repeat(128)).is_ok());
    assert!(Query::parse(&"é".repeat(129)).is_err());
    assert!(Snippet::parse(&"é".repeat(250)).is_ok());
    assert!(Snippet::parse(&"é".repeat(251)).is_err());
    assert!(Expiry::new(0).is_err());
    assert!(Expiry::new(limits::MAX_SAFE_INTEGER).is_ok());
    assert!(Expiry::new(limits::MAX_SAFE_INTEGER + 1).is_err());
}
#[test]
fn full_escaped_path_and_text_fit_their_envelopes() {
    let path = FilePath::parse(&"\"".repeat(limits::PATH_BYTES)).unwrap();
    let id = Id::parse(ID).unwrap();
    let request = ReadRequest::new(id, path.clone()).unwrap();
    let bytes = request.encode().unwrap();
    assert!(bytes.len() > 8192);
    assert!(ReadRequest::parse(&bytes).is_ok());
    let status = WriteStatus::new(id, path, State::Idle, Effect::None, false, None, None).unwrap();
    assert!(status.encode().unwrap().len() < limits::SMALL_BYTES);
    let text = Text::parse(&"\u{1}".repeat(limits::TEXT_BYTES)).unwrap();
    let request = SaveRequest::new(id, text).unwrap();
    let bytes = request.encode().unwrap();
    assert!(bytes.len() > 3 * 1024 * 1024);
    assert!(SaveRequest::parse(&bytes).is_ok());
}
#[test]
fn encoded_byte_depth_and_node_budgets_are_enforced() {
    let mut bytes = serde_json::to_vec(&json!({"workspace_id":ID})).unwrap();
    bytes.resize(limits::SMALL_BYTES + 1, b' ');
    assert!(matches!(ScopeRequest::parse(&bytes), Err(Error::Limit)));
    assert!(ScopeRequest::from_value(json!({"workspace_id":[[[ID]]]})).is_err());
    assert!(ScopeRequest::from_value(json!({"workspace_id":vec![ID;65]})).is_err());
}
#[test]
fn optional_status_fields_are_mandatory_nullable_and_unknown_fields_fail() {
    for key in ["error", "version"] {
        let mut value = status();
        value.as_object_mut().unwrap().remove(key);
        assert!(WriteStatus::from_value(value.clone()).is_err());
        assert!(serde_json::from_value::<WriteStatus>(value).is_err());
    }
    let mut value = status();
    value["extra"] = json!(true);
    assert!(WriteStatus::from_value(value).is_err());
    assert!(WriteStatus::from_value(status()).is_ok());
}
#[test]
fn write_status_distinguishes_success_unknown_and_independent_cleanup() {
    let mut value = status();
    value["state"] = json!("saved");
    assert!(WriteStatus::from_value(value.clone()).is_err());
    value["effect"] = json!("replaced");
    assert!(WriteStatus::from_value(value.clone()).is_err());
    value["version"] = json!(Version::of(b"after").as_str());
    assert!(WriteStatus::from_value(value.clone()).is_ok());
    value["cleanup_incomplete"] = json!(true);
    assert!(WriteStatus::from_value(value).is_err());
    let mut value = status();
    value["state"] = json!("failed");
    value["error"] = json!("file_io");
    value["cleanup_incomplete"] = json!(true);
    assert!(WriteStatus::from_value(value.clone()).is_ok());
    value["effect"] = json!("replaced");
    assert!(WriteStatus::from_value(value).is_ok());
    let mut value = status();
    value["state"] = json!("unknown");
    value["error"] = json!("file_result_unknown");
    value["effect"] = json!("unknown");
    assert!(WriteStatus::from_value(value).is_ok());
    let mut value = status();
    value["state"] = json!("failed");
    value["error"] = json!("file_result_unknown");
    assert!(WriteStatus::from_value(value).is_err());
}
#[test]
fn all_write_states_have_valid_current_shapes() {
    for state in ["idle", "queued", "writing", "committed"] {
        let mut v = status();
        v["state"] = json!(state);
        assert!(WriteStatus::from_value(v).is_ok());
    }
    let mut v = status();
    v["state"] = json!("cancelled");
    v["error"] = json!("file_cancelled");
    assert!(WriteStatus::from_value(v.clone()).is_ok());
    v["effect"] = json!("replaced");
    assert!(WriteStatus::from_value(v).is_err());
    assert!(State::Saved.terminal());
    assert!(!State::Committed.terminal());
}
#[test]
fn read_reply_requires_version_of_the_exact_text() {
    let text = "\u{feff}value\r\n";
    let v = json!({"document_id":ID,"path":"a.txt","text":text,"version":Version::of(text.as_bytes()).as_str(),"writable":true,"expires_at":10});
    assert!(ReadReply::from_value(v.clone()).is_ok());
    let mut wrong = v;
    wrong["text"] = json!("changed");
    assert!(ReadReply::from_value(wrong).is_err());
    assert!(Version::parse(&"F".repeat(64)).is_err());
}
#[test]
fn list_reply_has_finite_unique_ordered_literal_names() {
    let v = json!({"path":"","entries":[{"name":"dir","kind":"directory"},{"name":"a","kind":"file"}],"limited":false,"skipped":0});
    assert!(ListReply::from_value(v.clone()).is_ok());
    let mut wrong = v.clone();
    wrong["entries"].as_array_mut().unwrap().reverse();
    assert!(ListReply::from_value(wrong).is_err());
    let mut wrong = v.clone();
    wrong["entries"][1]["name"] = json!("dir");
    assert!(ListReply::from_value(wrong).is_err());
    let mut wrong = v;
    wrong["entries"] = json!(vec![json!({"name":"a","kind":"file"}); 2001]);
    assert!(ListReply::from_value(wrong).is_err());
    let entries = (0..600)
        .map(|i| {
            Entry::new(
                Name::parse(&format!("{i:04}{}", "x".repeat(251))).unwrap(),
                EntryKind::File,
            )
            .unwrap()
        })
        .collect();
    assert!(ListReply::new(RelativePath::parse("").unwrap(), entries, true, 0).is_err());
}
#[test]
fn search_matches_require_paired_nullable_line_and_snippet() {
    for v in [
        json!({"path":"a.txt","line":null,"snippet":null}),
        json!({"path":"a.txt","line":2,"snippet":"found"}),
    ] {
        assert!(Match::from_value(v).is_ok());
    }
    for v in [
        json!({"path":"a.txt","line":0,"snippet":"x"}),
        json!({"path":"a.txt","line":1,"snippet":null}),
        json!({"path":"a.txt","line":null}),
    ] {
        assert!(Match::from_value(v).is_err());
    }
    let matches = (0..101)
        .map(|_| Match::new(FilePath::parse("a.txt").unwrap(), None, None).unwrap())
        .collect();
    assert!(SearchReply::new(matches, true, 0).is_err());
}
#[test]
fn project_directory_and_scope_reply_are_current_absolute_values() {
    assert!(ProjectDirectory::parse("relative").is_err());
    assert!(ProjectDirectory::parse("/project").is_ok());
    let v = json!({"scope_id":ID,"workspace_id":ID,"project_dir":"/project","expires_at":10});
    assert!(ScopeReply::from_value(v).is_ok());
}
#[test]
fn dto_requires_objects_at_every_level() {
    assert!(ScopeRequest::parse(format!("[\"{ID}\"]").as_bytes()).is_err());
    assert!(serde_json::from_value::<ScopeRequest>(json!([ID])).is_err());
    assert!(Entry::from_value(json!(["a", "file"])).is_err());
    assert!(
        ListReply::from_value(
            json!({"path":"","entries":[["a","file"]],"limited":false,"skipped":0})
        )
        .is_err()
    );
    assert!(
        WriteStatus::from_value(json!([ID, "a.txt", "idle", "none", false, null, null])).is_err()
    );
}
#[test]
fn string_enums_reject_external_tag_objects() {
    assert!(
        SearchRequest::from_value(
            json!({"scope_id":ID,"path":"","query":"x","mode":{"name":null},"case_sensitive":false})
        )
        .is_err()
    );
    for key in ["state", "effect"] {
        let mut v = status();
        v[key] = if key == "state" {
            json!({"idle":null})
        } else {
            json!({"none":null})
        };
        assert!(WriteStatus::from_value(v).is_err());
    }
    assert!(Entry::from_value(json!({"name":"a","kind":{"file":null}})).is_err());
    assert!(serde_json::from_value::<ErrorCode>(json!({"file_io":null})).is_err());
}
