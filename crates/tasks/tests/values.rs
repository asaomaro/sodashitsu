use serde_json::{Value, json};
use sodashitsu_tasks::*;
const ID: &str = "00000000-0000-4000-8000-000000000001";
fn prepare() -> Value {
    json!({"pane_id":ID,"instance_id":ID,"kind":"codex","task_file":"instructions/task.md"})
}
fn ready() -> Value {
    json!({"task_id":ID,"kind":"codex","task_file":"private-name.md","state":"ready","pane_id":null,"run_id":null,"error":null,"save_effect":"none","cleanup_incomplete":false,"cancel_allowed":true})
}
#[test]
fn current_requests_have_exact_keys_and_no_owner_program_or_alias() {
    let parsed = Prepare::from_value(prepare()).unwrap();
    assert_eq!(serde_json::to_value(&parsed).unwrap(), prepare());
    assert_eq!(parsed.target().pane_id().to_string(), ID);
    assert_eq!(parsed.target().instance_id().to_string(), ID);
    assert_eq!(parsed.kind(), Kind::Codex);
    assert_eq!(parsed.task_file().as_str(), "instructions/task.md");
    for key in [
        "owner",
        "run",
        "program",
        "args",
        "project",
        "execution",
        "paneId",
    ] {
        let mut value = prepare();
        value[key] = json!("x");
        assert_eq!(Prepare::from_value(value).unwrap_err(), Error::Invalid);
    }
    let mut value = prepare();
    value.as_object_mut().unwrap().remove("instance_id");
    assert!(Prepare::from_value(value).is_err());
    assert!(Prepare::from_value(json!([])).is_err());
}
#[test]
fn parser_rejects_duplicate_keys_and_oversized_input() {
    assert_eq!(
        TaskRef::parse(format!(r#"{{"task_id":"{ID}","task_id":"{ID}"}}"#).as_bytes()).unwrap_err(),
        Error::Invalid
    );
    let value = format!(
        "{}{}",
        " ".repeat(limits::REQUEST_BYTES),
        serde_json::to_string(&prepare()).unwrap()
    );
    assert!(Prepare::parse(value.as_bytes()).is_err());
    let mut value = prepare();
    value["task_file"] = json!("x".repeat(limits::REQUEST_BYTES));
    assert_eq!(Prepare::from_value(value).unwrap_err(), Error::Limit);
}
#[test]
fn ids_are_full_canonical_nonnil_and_not_request_numbers() {
    for bad in [
        "1",
        "00000000",
        "00000000-0000-0000-0000-000000000000",
        "00000000000040008000000000000001",
        "00000000-0000-4000-8000-00000000000A",
    ] {
        let mut value = prepare();
        value["pane_id"] = json!(bad);
        assert!(Prepare::from_value(value).is_err());
        assert!(TaskRef::from_value(json!({"task_id":bad})).is_err());
    }
    assert!(TaskRef::from_value(json!({"task_id":1})).is_err());
    let target =
        Target::parse(format!(r#"{{"pane_id":"{ID}","instance_id":"{ID}"}}"#).as_bytes()).unwrap();
    assert_eq!(
        Target::from_value(serde_json::to_value(&target).unwrap()).unwrap(),
        target
    );
    assert_eq!(
        TaskRef::new(Id::parse(ID).unwrap()).task_id().to_string(),
        ID
    );
    assert!(Target::from_value(json!({"pane_id":ID,"instance_id":ID,"task_id":ID})).is_err());
}
#[test]
fn paths_are_relative_bounded_and_not_legacy_shell_strings() {
    for bad in [
        "", "/tmp/a", "../a", "a/../b", "a//b", "a/./b", "a\\b", "C:a", "a\0b", "a/",
    ] {
        let mut value = prepare();
        value["task_file"] = json!(bad);
        assert!(Prepare::from_value(value).is_err());
    }
    let mut value = prepare();
    value["task_file"] = json!("a".repeat(4096));
    assert!(Prepare::from_value(value).is_ok());
    let mut value = prepare();
    value["task_file"] = json!("a".repeat(4097));
    assert!(Prepare::from_value(value).is_err());
    let mut value = prepare();
    value["task_file"] = json!(vec!["a"; 65].join("/"));
    assert!(Prepare::from_value(value).is_err());
    let mut value = prepare();
    value["task_file"] = json!("literal $(touch secret); task.md");
    assert!(Prepare::from_value(value).is_ok());
}
#[test]
fn kinds_use_documented_interactive_flags_and_literal_prompt() {
    let snapshot = "--help\nquotes '\"; $(touch marker) & 日本語\n";
    for kind in Kind::ALL {
        assert_eq!(Kind::parse(kind.name()).unwrap(), kind);
        let args = kind.initial_args(snapshot).unwrap();
        let prompt = args.last().unwrap().to_str().unwrap();
        assert!(prompt.starts_with("Carry out"));
        assert!(prompt.ends_with(snapshot));
        match kind {
            Kind::Agy => {
                assert_eq!(args.len(), 2);
                assert_eq!(args[0], "--prompt-interactive");
            }
            Kind::Copilot => {
                assert_eq!(args.len(), 2);
                assert_eq!(args[0], "-i");
            }
            _ => assert_eq!(args.len(), 1),
        }
    }
    for invalid in ["CLAUDE", "claude-code", "node", "bash", ""] {
        assert!(Kind::parse(invalid).is_err());
    }
}
#[test]
fn prompt_bytes_are_task_bounded_and_empty_nul_rejected() {
    assert!(Kind::Claude.initial_args(&"a".repeat(65536)).is_ok());
    assert_eq!(
        Kind::Claude.initial_args(&"a".repeat(65537)).unwrap_err(),
        Error::Limit
    );
    assert_eq!(Kind::Claude.initial_args("").unwrap_err(), Error::Invalid);
    assert_eq!(
        Kind::Claude.initial_args("a\0b").unwrap_err(),
        Error::Invalid
    );
    assert!(Kind::Muse.initial_args(&"あ".repeat(21845)).is_ok());
    assert_eq!(
        Kind::Muse.initial_args(&"あ".repeat(21846)).unwrap_err(),
        Error::Limit
    );
}
#[test]
fn kinds_response_has_exact_order_boolean_and_no_paths() {
    let kinds = Kinds::new([true, false, true, false, true]);
    let value = serde_json::to_value(&kinds).unwrap();
    assert_eq!(
        Kinds::parse(serde_json::to_vec(&value).unwrap().as_slice()).unwrap(),
        kinds
    );
    assert!(kinds.available(Kind::Claude));
    assert!(!kinds.available(Kind::Codex));
    let mut wrong = value.clone();
    wrong["kinds"][0]["available"] = json!(1);
    assert!(Kinds::from_value(wrong).is_err());
    let mut wrong = value.clone();
    wrong["kinds"][0]["path"] = json!("/secret");
    assert!(Kinds::from_value(wrong).is_err());
    let mut wrong = value.clone();
    wrong["kinds"].as_array_mut().unwrap().swap(0, 1);
    assert!(Kinds::from_value(wrong).is_err());
    let mut wrong = value;
    wrong["kinds"].as_array_mut().unwrap().pop();
    assert!(Kinds::from_value(wrong).is_err());
}
#[test]
fn status_is_exact_nullable_and_never_fabricates_success() {
    let status = Status::parse(&serde_json::to_vec(&ready()).unwrap()).unwrap();
    assert_eq!(serde_json::to_value(&status).unwrap(), ready());
    assert_eq!(status.state(), State::Ready);
    assert!(status.cancel_allowed());
    for key in ["pane_id", "run_id", "error", "cancel_allowed"] {
        let mut value = ready();
        value.as_object_mut().unwrap().remove(key);
        assert!(Status::from_value(value).is_err());
    }
    for (key, bad) in [
        ("state", json!("completed")),
        ("error", json!("secret failure")),
        ("cancel_allowed", json!(false)),
        ("pane_id", json!(ID)),
        ("cleanup_incomplete", json!(true)),
        ("save_effect", json!("unknown")),
    ] {
        let mut value = ready();
        value[key] = bad;
        assert!(Status::from_value(value).is_err());
    }
    let mut value = ready();
    value["state"] = json!("started");
    value["cancel_allowed"] = json!(false);
    assert!(Status::from_value(value.clone()).is_err());
    value["pane_id"] = json!(ID);
    value["run_id"] = json!(ID);
    value["save_effect"] = json!("replaced");
    let started = Status::from_value(value.clone()).unwrap();
    assert!(started.state().terminal());
    assert!(!started.cancel_allowed());
    value["cleanup_incomplete"] = json!(true);
    assert!(Status::from_value(value).is_err());
}
#[test]
fn failed_cancelled_unknown_remain_distinct_with_actual_save_effect() {
    let mut value = ready();
    value["cancel_allowed"] = json!(false);
    for (state, error) in [
        ("failed", "task_spawn_failed"),
        ("cancelled", "task_cancelled"),
        ("unknown", "task_result_unknown"),
    ] {
        value["state"] = json!(state);
        value["error"] = json!(error);
        assert!(
            Status::from_value(value.clone())
                .unwrap()
                .state()
                .terminal()
        );
        let mut invalid = value.clone();
        invalid["error"] = Value::Null;
        assert!(Status::from_value(invalid).is_err());
    }
    value["pane_id"] = json!(ID);
    value["save_effect"] = json!("unknown");
    value["cleanup_incomplete"] = json!(true);
    let status = Status::from_value(value).unwrap();
    assert_eq!(status.save_effect(), SaveEffect::Unknown);
    assert!(status.cleanup_incomplete());
}
#[test]
fn diagnostics_redact_path_and_only_fixed_errors_exist() {
    let mut value = prepare();
    value["task_file"] = json!("secret-marker-task.md");
    let parsed = Prepare::from_value(value).unwrap();
    assert!(!format!("{parsed:?}").contains("secret-marker"));
    let status = Status::from_value(ready()).unwrap();
    assert!(!format!("{status:?}").contains("private-name"));
    assert_eq!(Error::Io.to_string(), "task IO failed");
}

#[test]
fn precommit_cleanup_failure_is_reportable_without_target_replacement() {
    // Persistence reports cleanup independently of TargetEffect (operation.rs settlement).
    for pane in [Value::Null, json!(ID)] {
        let mut value = ready();
        value["state"] = json!("failed");
        value["pane_id"] = pane;
        value["error"] = json!("task_save_failed");
        value["cleanup_incomplete"] = json!(true);
        value["cancel_allowed"] = json!(false);
        let status = Status::from_value(value.clone()).unwrap();
        assert_eq!(status.save_effect(), SaveEffect::None);
        assert!(status.cleanup_incomplete());
        assert_eq!(serde_json::to_value(status).unwrap(), value);
    }
}

#[test]
fn maximum_accepted_prepare_path_roundtrips_through_larger_status_envelope() {
    // JSON escaping and response fields add overhead to the same accepted path.
    let mut accepted = None;
    for n in 2600..2800 {
        let path = vec!["\u{1}"; n]
            .chunks(200)
            .map(|parts| parts.concat())
            .collect::<Vec<_>>()
            .join("/");
        let mut input = prepare();
        input["task_file"] = json!(path);
        match Prepare::from_value(input) {
            Ok(value) => accepted = Some(value),
            Err(Error::Limit) => break,
            Err(error) => panic!("unexpected category {error:?}"),
        }
    }
    let input = accepted.unwrap();
    let status = Status::new(StatusInput {
        task_id: Id::parse(ID).unwrap(),
        kind: input.kind(),
        task_file: input.task_file().clone(),
        state: State::Ready,
        pane_id: None,
        run_id: None,
        error: None,
        save_effect: SaveEffect::None,
        cleanup_incomplete: false,
    })
    .unwrap();
    let bytes = serde_json::to_vec(&status).unwrap();
    assert!(bytes.len() > limits::REQUEST_BYTES);
    assert!(Status::parse(&bytes).is_ok());
}
