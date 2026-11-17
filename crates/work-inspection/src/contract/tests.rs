use super::*;
use serde_json::{Value, json};
fn id(n: u32) -> Id {
    Id::parse(&format!("00000000-0000-4000-8000-{n:012x}")).unwrap()
}
fn source() -> Source {
    Source::new(Role::Project, Some(0)).unwrap()
}
fn skill(n: u32) -> Skill {
    Skill::new(
        id(n),
        "sample".into(),
        "description".into(),
        source(),
        FilePath::parse("sample/SKILL.md").unwrap(),
        Version::of(b"data"),
        false,
        false,
        false,
    )
    .unwrap()
}
fn reply() -> InspectReply {
    InspectReply::new(
        id(1),
        id(2),
        Kind::Codex,
        Expiry::new(1000).unwrap(),
        false,
        vec![],
        0,
        vec![skill(3)],
        vec![],
    )
    .unwrap()
}
#[test]
fn strict_requests_reject_unknown_duplicate_missing_and_wrong_shapes() {
    let good = InspectRequest::new(id(2), Kind::Codex)
        .unwrap()
        .encode()
        .unwrap();
    assert_eq!(InspectRequest::parse(&good).unwrap().workspace_id(), &id(2));
    for value in [
        json!({"workspace_id":id(2)}),
        json!({"workspace_id":id(2),"kind":"node"}),
        json!({"workspace_id":id(2),"kind":"codex","root":"/secret"}),
        json!([id(2), "codex"]),
        json!({"workspace_id":"00000000-0000-0000-0000-000000000000","kind":"codex"}),
    ] {
        assert!(InspectRequest::parse(&serde_json::to_vec(&value).unwrap()).is_err());
    }
    let duplicate = format!(
        "{{\"workspace_id\":\"{}\",\"kind\":\"codex\",\"kind\":\"claude\"}}",
        id(2)
    );
    assert!(InspectRequest::parse(duplicate.as_bytes()).is_err());
    assert!(
        ReadRequest::parse(
            &serde_json::to_vec(&json!({"catalogue_id":id(1),"item_id":id(3)})).unwrap()
        )
        .is_err()
    );
    assert!(
        ReadRequest::parse(
            &ReadRequest::new(id(1), id(3), None)
                .unwrap()
                .encode()
                .unwrap()
        )
        .is_ok()
    );
    for path in [
        "/etc/passwd",
        "../secret",
        "a/../secret",
        "a\\secret",
        ".git/config",
        "",
        "SKILL.md",
    ] {
        assert!(
            ReadRequest::parse(
                &serde_json::to_vec(&json!({"catalogue_id":id(1),"item_id":id(3),"path":path}))
                    .unwrap()
            )
            .is_err(),
            "{path}"
        );
    }
}
#[test]
fn source_role_ancestor_and_null_presence_are_exact() {
    assert!(Source::new(Role::Project, Some(16)).is_ok());
    for (role, ancestor) in [
        (Role::Project, None),
        (Role::Project, Some(17)),
        (Role::User, Some(0)),
        (Role::Engine, Some(1)),
        (Role::Admin, Some(0)),
    ] {
        assert!(Source::new(role, ancestor).is_err());
    }
    assert!(Source::parse(br#"{"role":"user"}"#).is_err());
    assert!(Source::parse(br#"{"role":"user","ancestor":null}"#).is_ok());
    assert!(Source::parse(br#"{"role":"project","ancestor":1.5}"#).is_err());
    assert!(Source::parse(br#"["project",0]"#).is_err());
}
#[test]
fn catalogue_identity_diagnostics_flags_and_limits_are_checked() {
    let original: Value = serde_json::from_slice(&reply().encode().unwrap()).unwrap();
    assert!(InspectReply::parse(&serde_json::to_vec(&original).unwrap()).is_ok());
    let mut cases = vec![];
    let mut v = original.clone();
    let duplicate = v["skills"][0].clone();
    v["skills"].as_array_mut().unwrap().push(duplicate);
    cases.push(v);
    for key in ["catalogue_id", "workspace_id"] {
        let mut v = original.clone();
        v["skills"][0]["id"] = v[key].clone();
        cases.push(v);
    }
    let mut v = original.clone();
    v["rules"] = json!([{"id":id(3),"source":{"role":"project","ancestor":0},"path":"AGENTS.md","version":Version::of(b"rule")}]);
    cases.push(v);
    for field in ["name_default", "description_default", "nonstandard_name"] {
        let mut v = original.clone();
        v["skills"][0][field] = json!(true);
        cases.push(v);
    }
    let mut v = original.clone();
    v["partial"] = json!(true);
    cases.push(v);
    for count in [0, 4097] {
        let mut v = original.clone();
        v["partial"] = json!(true);
        v["diagnostics"] = json!([{"code":"limit","count":count}]);
        cases.push(v);
    }
    let mut v = original.clone();
    v["partial"] = json!(true);
    v["diagnostics"] = json!([{"code":"limit","count":1},{"code":"limit","count":2}]);
    cases.push(v);
    let mut v = original.clone();
    v["duplicates"] = json!(2001);
    cases.push(v);
    let mut v = original.clone();
    v["kind"] = json!("claude");
    v["skills"][0]["source"] = json!({"role":"admin","ancestor":null});
    cases.push(v);
    let mut v = original.clone();
    v["skills"][0]["extra"] = json!(1);
    cases.push(v);
    for v in cases {
        assert!(
            InspectReply::parse(&serde_json::to_vec(&v).unwrap()).is_err(),
            "{v}"
        );
    }
    let skills = (0..=limits::SKILLS)
        .map(|i| skill(100 + i as u32))
        .collect();
    assert!(
        InspectReply::new(
            id(1),
            id(2),
            Kind::Codex,
            Expiry::new(1000).unwrap(),
            false,
            vec![],
            0,
            skills,
            vec![]
        )
        .is_err()
    );
    let good = Diagnostic::new(DiagnosticCode::Limit, 1).unwrap();
    assert!(
        InspectReply::new(
            id(1),
            id(2),
            Kind::Codex,
            Expiry::new(1000).unwrap(),
            true,
            vec![good],
            0,
            vec![],
            vec![]
        )
        .is_ok()
    );
}
#[test]
fn read_reply_requires_actual_hash_and_literal_resource_path() {
    let good = ReadReply::new(
        id(1),
        id(3),
        None,
        Version::of(b"hello"),
        Text::parse("hello").unwrap(),
    )
    .unwrap();
    assert!(ReadReply::parse(&good.encode().unwrap()).is_ok());
    assert!(
        ReadReply::new(
            id(1),
            id(3),
            None,
            Version::of(b"other"),
            Text::parse("hello").unwrap()
        )
        .is_err()
    );
    assert!(
        ReadReply::new(
            id(1),
            id(1),
            None,
            Version::of(b""),
            Text::parse("").unwrap()
        )
        .is_err()
    );
    let mut v: Value = serde_json::from_slice(&good.encode().unwrap()).unwrap();
    v["version"] = json!("0".repeat(63));
    assert!(ReadReply::parse(&serde_json::to_vec(&v).unwrap()).is_err());
}
#[test]
fn request_and_reply_byte_and_depth_limits_are_real() {
    assert!(InspectRequest::parse(&vec![b' '; limits::SMALL_BYTES + 1]).is_err());
    let deep = format!("{}0{}", "[".repeat(8), "]".repeat(8));
    assert!(InspectRequest::parse(deep.as_bytes()).is_err());
    assert!(InspectReply::parse(&vec![b' '; limits::LARGE_BYTES + 1]).is_err());
    assert!(ReadReply::parse(&vec![b' '; limits::LARGE_BYTES + 1]).is_err());
}

#[test]
fn catalogue_and_workspace_ids_cannot_name_the_same_entity() {
    assert!(
        InspectReply::new(
            id(1),
            id(1),
            Kind::Codex,
            Expiry::new(1000).unwrap(),
            false,
            vec![],
            0,
            vec![],
            vec![]
        )
        .is_err()
    );
    let mut v: Value = serde_json::from_slice(&reply().encode().unwrap()).unwrap();
    v["workspace_id"] = v["catalogue_id"].clone();
    assert!(InspectReply::parse(&serde_json::to_vec(&v).unwrap()).is_err());
}
