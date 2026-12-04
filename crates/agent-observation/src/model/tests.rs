use super::*;
use serde_json::json;
fn request() -> Request {
    Request::new(Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4()).unwrap()
}
fn reply() -> Reply {
    Reply::new(
        request(),
        1000,
        Status::Observed,
        Some(Agent::new(Uuid::new_v4(), Kind::Codex, Evidence::ScreenIdle).unwrap()),
    )
    .unwrap()
}
fn bytes(value: Value) -> Vec<u8> {
    serde_json::to_vec(&value).unwrap()
}

#[test]
fn current_request_and_reply_roundtrip_preserve_typed_fields() {
    let request = request();
    assert_eq!(Request::parse(&request.encode().unwrap()).unwrap(), request);
    let reply = reply();
    assert_eq!(Reply::parse(&reply.encode().unwrap()).unwrap(), reply);
    assert_eq!(reply.agent().unwrap().state(), State::Idle);
    assert_eq!(reply.request().workspace_id(), reply.workspace_id);
}
#[test]
fn request_rejects_arbitrary_pid_paths_aliases_arrays_and_missing_fields() {
    let request = request();
    let original = serde_json::to_value(request).unwrap();
    for (key, value) in [
        ("pid", json!(1)),
        ("path", json!("/proc/1")),
        ("paneId", json!(request.pane_id)),
        ("state", json!("idle")),
        ("owner", json!("foreign")),
    ] {
        let mut v = original.clone();
        v[key] = value;
        assert!(Request::parse(&bytes(v)).is_err(), "{key}");
    }
    for key in ["workspace_id", "pane_id", "run_id"] {
        let mut v = original.clone();
        v.as_object_mut().unwrap().remove(key);
        assert!(Request::parse(&bytes(v)).is_err());
    }
    assert!(
        Request::parse(&bytes(json!([
            request.workspace_id,
            request.pane_id,
            request.run_id
        ])))
        .is_err()
    );
}
#[test]
fn canonical_non_nil_distinct_uuid_required_at_wire_and_constructor() {
    let mut v = serde_json::to_value(request()).unwrap();
    for invalid in [
        "00000000-0000-0000-0000-000000000000",
        "AAAAAAAA-AAAA-4AAA-8AAA-AAAAAAAAAAAA",
        "aaaaaaaaaaaa4aaa8aaaaaaaaaaaaaaa",
        "{aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa}",
        "0001",
    ] {
        v["run_id"] = json!(invalid);
        assert!(Request::parse(&bytes(v.clone())).is_err(), "{invalid}");
    }
    assert!(Request::new(Uuid::nil(), Uuid::new_v4(), Uuid::new_v4()).is_err());
    let same = Uuid::new_v4();
    assert!(Request::new(same, same, Uuid::new_v4()).is_err());
}
#[test]
fn duplicate_keys_and_trailing_json_never_disappear_in_value_conversion() {
    let b = request().encode().unwrap();
    let original = std::str::from_utf8(&b).unwrap();
    let duplicate = format!("{{\"run_id\":\"{}\",{}", Uuid::new_v4(), &original[1..]);
    assert!(Request::parse(duplicate.as_bytes()).is_err());
    assert!(Request::parse(format!("{original} {{}}").as_bytes()).is_err());
    let raw = String::from_utf8(reply().encode().unwrap()).unwrap();
    assert!(
        Reply::parse(
            raw.replace(
                "\"kind\":\"codex\"",
                "\"kind\":\"codex\",\"kind\":\"claude\""
            )
            .as_bytes()
        )
        .is_err()
    );
}
#[test]
fn exact_input_budget_applies_before_typed_decode() {
    assert_eq!(
        Request::parse(&vec![b' '; limits::REQUEST_BYTES + 1]),
        Err(Error::Limit)
    );
    assert_eq!(
        Reply::parse(&vec![b' '; limits::REPLY_BYTES + 1]),
        Err(Error::Limit)
    );
}
#[test]
fn reply_requires_explicit_agent_and_exact_version_time_and_context() {
    let original = serde_json::to_value(reply()).unwrap();
    for key in [
        "agent",
        "version",
        "expires_at",
        "observed_at",
        "workspace_id",
    ] {
        let mut v = original.clone();
        v.as_object_mut().unwrap().remove(key);
        assert!(Reply::parse(&bytes(v)).is_err(), "{key}");
    }
    for (key, value) in [
        ("version", json!(2)),
        ("expires_at", json!(6001)),
        ("observed_at", json!(0)),
        ("observed_at", json!(1.5)),
        ("observed_at", json!(limits::SAFE_INTEGER)),
        ("ready", json!(true)),
    ] {
        let mut v = original.clone();
        v[key] = value;
        assert!(Reply::parse(&bytes(v)).is_err(), "{key}");
    }
    let mut v = original.clone();
    v["agent"]["id"] = v["run_id"].clone();
    assert!(Reply::parse(&bytes(v)).is_err());
}
#[test]
fn status_agent_state_evidence_must_agree_and_other_kinds_remain_unknown() {
    for status in [
        Status::Unrecognized,
        Status::Unknown,
        Status::NotRunning,
        Status::Stale,
        Status::Unsupported,
    ] {
        assert!(Reply::new(request(), 1, status, None).is_ok());
        assert!(Reply::new(request(), 1, status, reply().agent()).is_err());
    }
    assert!(Reply::new(request(), 1, Status::Observed, None).is_err());
    let mut v = serde_json::to_value(reply()).unwrap();
    v["agent"]["state"] = json!("working");
    assert!(Reply::parse(&bytes(v)).is_err());
    for kind in [
        Kind::Muse,
        Kind::Agy,
        Kind::Copilot,
        Kind::Bob,
        Kind::Grok,
        Kind::Cursor,
    ] {
        for evidence in [
            Evidence::ScreenIdle,
            Evidence::ScreenBlocked,
            Evidence::ScreenWorking,
            Evidence::None,
        ] {
            let agent = Agent::new(Uuid::new_v4(), kind, evidence).unwrap();
            let value = serde_json::to_value(agent).unwrap();
            let parsed = Agent::parse(value).unwrap();
            assert_eq!(
                (parsed.kind(), parsed.state(), parsed.evidence()),
                (kind, evidence.state(), evidence)
            );
        }
    }
}
#[test]
fn nested_agent_is_a_strict_object_with_no_secret_ready_or_report_fields() {
    let original = serde_json::to_value(reply()).unwrap();
    for key in [
        "argv",
        "screen",
        "path",
        "model_ready",
        "reported",
        "input_allowed",
        "completion_seq",
    ] {
        let mut v = original.clone();
        v["agent"][key] = json!("private-fixture");
        assert!(Reply::parse(&bytes(v)).is_err(), "{key}");
    }
    let mut v = original;
    v["agent"] = json!([Uuid::new_v4(), "codex", "idle", "screen_idle"]);
    assert!(Reply::parse(&bytes(v)).is_err());
}
#[test]
fn freshness_has_exact_half_open_interval_and_does_not_accept_clock_rollback() {
    let r = reply();
    assert!(!r.fresh_at(999));
    assert!(r.fresh_at(1000));
    assert!(r.fresh_at(5999));
    assert!(!r.fresh_at(6000));
    assert_eq!(r.expires_at() - r.observed_at(), 5000);
}

#[test]
fn observation_name_is_optional_bounded_and_strict() {
    use sodashitsu_protocol::agent_names::AgentName;
    let request = Request::new(Uuid::from_u128(1), Uuid::from_u128(2), Uuid::from_u128(3)).unwrap();
    let agent = Agent::new(Uuid::from_u128(4), Kind::Claude, Evidence::ScreenIdle).unwrap();
    let name = AgentName::parse("worker_1").unwrap();
    let reply = Reply::new(
        request,
        100,
        Status::Observed,
        Some(agent.with_name(Some(name))),
    )
    .unwrap();
    let bytes = reply.encode().unwrap();
    assert_eq!(
        Reply::parse(&bytes).unwrap().agent().unwrap().name(),
        Some(name)
    );
    let mut value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    value["agent"]["name"] = serde_json::Value::Null;
    assert!(Reply::parse(&serde_json::to_vec(&value).unwrap()).is_err());
    value["agent"]["name"] = serde_json::json!("Worker");
    assert!(Reply::parse(&serde_json::to_vec(&value).unwrap()).is_err());
    value["agent"].as_object_mut().unwrap().remove("name");
    assert!(
        Reply::parse(&serde_json::to_vec(&value).unwrap())
            .unwrap()
            .agent()
            .unwrap()
            .name()
            .is_none()
    );
}
