#![cfg(feature = "auth")]
use serde_json::{Value, json};
use sodashitsu_server::auth::*;
fn document() -> Value {
    json!({"schema_version":1,"credential":{"state":"active","record":{
        "generation":"c4945a3e-a411-48ab-b276-f72ff0575d33", "verifier":vec![7;32],"issued_ms":0
    }},"sessions":[{"verifier":vec![8;32],"issued_ms":0,"last_used_ms":12}]})
}
fn parse(v: &Value) -> Result<AuthData> {
    AuthData::parse(&serde_json::to_vec(v).unwrap())
}
#[test]
fn native_schema_roundtrip_and_required_fields() {
    let v = document();
    let d = parse(&v).unwrap();
    assert_eq!(d.session_count(), 1);
    assert_eq!(
        serde_json::from_slice::<Value>(&d.to_json().unwrap()).unwrap(),
        v
    );
    let empty = AuthData::empty();
    assert_eq!(
        serde_json::from_slice::<Value>(&empty.to_json().unwrap()).unwrap(),
        json!({"schema_version":1,"credential":{"state":"uninitialized"},"sessions":[]})
    );
    for key in ["schema_version", "credential", "sessions"] {
        let mut missing = v.clone();
        missing.as_object_mut().unwrap().remove(key);
        assert!(parse(&missing).is_err(), "missing {key}");
        let mut null = v.clone();
        null[key] = Value::Null;
        assert!(parse(&null).is_err(), "null {key}");
    }
    for key in ["generation", "verifier", "issued_ms"] {
        let mut missing = v.clone();
        missing["credential"]["record"]
            .as_object_mut()
            .unwrap()
            .remove(key);
        assert!(parse(&missing).is_err(), "missing token {key}");
    }
    for key in ["verifier", "issued_ms", "last_used_ms"] {
        let mut missing = v.clone();
        missing["sessions"][0].as_object_mut().unwrap().remove(key);
        assert!(parse(&missing).is_err(), "missing session {key}");
    }
}
#[test]
fn invalid_schema_version_unknown_fields_and_records_are_rejected() {
    let base = document();
    for pointer in ["", "/credential", "/credential/record", "/sessions/0"] {
        let mut v = base.clone();
        v.pointer_mut(pointer)
            .unwrap()
            .as_object_mut()
            .unwrap()
            .insert("unexpected".into(), json!(true));
        assert!(parse(&v).is_err(), "{pointer}");
    }
    for version in [json!(0), json!(2), json!(1.0), json!("1"), json!(-1)] {
        let mut v = base.clone();
        v["schema_version"] = version;
        assert!(parse(&v).is_err());
    }
    for generation in ["not-a-uuid", "00000000-0000-0000-0000-000000000000"] {
        let mut v = base.clone();
        v["credential"]["record"]["generation"] = json!(generation);
        assert!(parse(&v).is_err());
    }
    let mut v = base.clone();
    v["sessions"]
        .as_array_mut()
        .unwrap()
        .push(base["sessions"][0].clone());
    assert!(parse(&v).is_err());
    let mut v = base.clone();
    v["sessions"][0]["issued_ms"] = json!(13);
    assert!(parse(&v).is_err());
    for timestamp in [json!(-1), json!(0.5), json!("0")] {
        let mut v = base.clone();
        v["sessions"][0]["issued_ms"] = timestamp;
        assert!(parse(&v).is_err());
    }
    let mut v = base;
    v["credential"] = json!({"state":"uninitialized","record":{}});
    assert!(parse(&v).is_err());
    assert!(AuthData::parse(b"{\"schema_version\":1,\"schema_version\":1,\"credential\":{\"state\":\"uninitialized\"},\"sessions\":[]}").is_err());
}
#[test]
fn canonical_secret_verifier_and_redaction() {
    let zero = Secret::from_bytes([0; 32]);
    assert_eq!(zero.expose(), "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA");
    assert_eq!(Secret::parse(zero.expose()).unwrap(), zero);
    assert!(matches_verifier(&zero, &verifier(&zero)));
    assert!(!matches_verifier(
        &Secret::from_bytes([1; 32]),
        &verifier(&zero)
    ));
    // SHA256 of the canonical 43 ASCII 'A' bytes, independently computed.
    assert_eq!(
        verifier(&zero),
        [
            15, 0, 115, 133, 182, 249, 212, 183, 238, 178, 116, 134, 5, 175, 225, 169, 132, 160,
            163, 191, 163, 240, 20, 208, 158, 42, 120, 76, 233, 229, 205, 26
        ]
    );
    for bad in [
        "".to_string(),
        "A".repeat(42),
        "A".repeat(44),
        format!("{}=", zero.expose()),
        "日".repeat(43),
        format!("{}B", "A".repeat(42)),
    ] {
        assert_eq!(Secret::parse(&bad), Err(Error::InvalidCredential));
    }
    assert_eq!(format!("{zero:?}"), "Secret([redacted])");
    assert!(!format!("{:?}", parse(&document()).unwrap()).contains("c4945a3e"));
    let a = random_secret().unwrap();
    let b = random_secret().unwrap();
    assert_ne!(a, b);
    assert_eq!(a.expose().len(), 43);
    assert_eq!(Secret::parse(a.expose()).unwrap(), a);
}
#[test]
fn cookies_use_only_canonical_current_credentials() {
    let cookie = CookieName::default();
    let id = Secret::from_bytes([0; 32]);
    let name = cookie.as_str();
    let header = format!("unrelated=x; \t{name}={} \t", id.expose());
    assert_eq!(cookie.parse(Some(&header)), Some(id.clone()));
    for header in [
        format!("{name}={};{name}={}", id.expose(), id.expose()),
        format!("{name}=%41{}", "A".repeat(42)),
        format!("{name}={}==", id.expose()),
        format!("\u{a0}{name}={}", id.expose()),
        format!("{name}=\"{}\"", id.expose()),
        format!("{name}={}\r\n", id.expose()),
        "x".repeat(MAX_COOKIE_BYTES + 1),
    ] {
        assert!(cookie.parse(Some(&header)).is_none(), "{header:?}");
    }
    assert!(cookie.parse(None).is_none());
    assert_eq!(
        cookie.build_set(&id, true).unwrap(),
        format!(
            "{name}={}; Path=/; HttpOnly; SameSite=Strict; Max-Age=1209600; Secure",
            id.expose()
        )
    );
    assert_eq!(
        cookie.build_clear(false).unwrap(),
        format!("{name}=; Path=/; HttpOnly; SameSite=Strict; Max-Age=0")
    );
    assert_eq!(
        CookieName::for_session(Some("work-1")).unwrap().as_str(),
        "soda_rust_session_work-1"
    );
    for name in ["", "bad; injected=value", "日本語", "white space", "line\n"] {
        assert!(CookieName::new(name).is_err());
    }
    assert!(CookieName::for_session(Some("bad/path")).is_err());
}
#[test]
fn storage_limits_and_exact_verifier_width() {
    assert!(matches!(
        AuthData::parse(&vec![b' '; MAX_AUTH_DATA_BYTES + 1]),
        Err(Error::LimitExceeded)
    ));
    let mut v = document();
    let row = v["sessions"][0].clone();
    v["sessions"] = json!(vec![row; MAX_SESSIONS + 1]);
    assert!(matches!(parse(&v), Err(Error::LimitExceeded)));
    for bad in [
        json!([0, 1]),
        json!(vec![0; 33]),
        json!(vec![256; 32]),
        json!("abcd"),
    ] {
        let mut v = document();
        v["sessions"][0]["verifier"] = bad;
        assert!(parse(&v).is_err());
    }
}

#[test]
fn uninitialized_credential_rejects_record_even_null_in_either_key_order() {
    for credential in [
        r#"{"state":"uninitialized","record":null}"#,
        r#"{"record":null,"state":"uninitialized"}"#,
    ] {
        let bytes = format!(r#"{{"schema_version":1,"credential":{credential},"sessions":[]}}"#);
        assert!(
            AuthData::parse(bytes.as_bytes()).is_err(),
            "unexpected nullable record accepted"
        );
    }
}
