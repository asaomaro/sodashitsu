#![cfg(feature = "auth")]
use serde_json::{Value, json};
use sodashitsu_server::auth::*;
fn oracle() -> Value {
    serde_json::from_str(include_str!("../../../tools/compat/auth/oracle.json")).unwrap()
}
#[test]
fn auth_file_shape_matches_frozen_zod() {
    let o = oracle();
    let cases = o["schemaCases"].as_array().unwrap();
    assert_eq!(cases.len(), 36);
    for c in cases {
        let actual = AuthData::parse(&serde_json::to_vec(&c["input"]).unwrap());
        assert_eq!(
            actual.is_ok(),
            c["accepted"].as_bool().unwrap(),
            "{}",
            c["name"]
        );
        if let Ok(actual) = actual {
            assert_eq!(
                serde_json::from_slice::<Value>(&actual.to_json().unwrap()).unwrap(),
                c["output"],
                "{}",
                c["name"]
            );
        }
    }
    let d = AuthData::parse(br#"{"schema":1.0,"token":null,"sessions":[]}"#).unwrap();
    assert_eq!(d.session_count(), 0);
}
#[test]
fn canonical_timestamp_profile_and_explicit_refusals() {
    for c in oracle()["timestampCases"].as_array().unwrap() {
        let actual = canonical_millis(c["input"].as_str().unwrap());
        if c["rustSupported"] == true {
            assert_eq!(actual.unwrap(), c["sourceParsedMs"].as_i64().unwrap());
        } else {
            assert_eq!(actual, Err(Error::UnsupportedTimestamp));
        }
    }
    assert_eq!(iso_millis(0).unwrap(), "1970-01-01T00:00:00.000Z");
    assert_eq!(iso_millis(i64::MAX), Err(Error::Clock));
}
#[test]
fn cookie_scenarios_and_js_unicode_percent_edges() {
    let o = oracle();
    let mut count = 0;
    for c in o["cases"].as_array().unwrap() {
        let name = CookieName::for_session(c["sessionName"].as_str()).unwrap();
        for (op, expected) in c["ops"]
            .as_array()
            .unwrap()
            .iter()
            .zip(c["results"].as_array().unwrap())
        {
            if op["type"] != "cookie" {
                continue;
            }
            count += 1;
            let expected = &expected["result"];
            assert_eq!(
                name.build_set(
                    &Secret::new(op["value"].as_str().unwrap().into()),
                    op["secure"] == true
                )
                .unwrap(),
                expected["set"]
            );
            assert_eq!(
                name.build_clear(op["secure"] == true).unwrap(),
                expected["clear"]
            );
            assert_eq!(
                name.parse(op["header"].as_str())
                    .map(|s| s.expose().to_string()),
                expected["parsed"].as_str().map(str::to_string)
            );
        }
    }
    assert_eq!(count, 60);
    let edges = o["cookieCases"].as_array().unwrap();
    assert_eq!(edges.len(), 38);
    for c in edges {
        assert_eq!(
            CookieName::default()
                .parse(c["header"].as_str())
                .map(|s| s.expose().to_string()),
            c["parsed"].as_str().map(str::to_string),
            "{}",
            c["name"]
        );
    }
}
#[tokio::test]
async fn node_scrypt_vectors_and_constant_length_verification() {
    let pool = CryptoPool::new();
    let o = oracle();
    let vectors = o["vectors"].as_array().unwrap();
    assert_eq!(vectors.len(), 6);
    for v in vectors {
        let key = pool
            .derive(
                Secret::new(v["password"].as_str().unwrap().into()),
                hex_prefix(v["salt"].as_str().unwrap()),
            )
            .unwrap()
            .wait()
            .await
            .unwrap();
        assert_eq!(hex_string(key.expose()), v["hash"].as_str().unwrap());
        assert!(verify_derived(
            &key,
            &Secret::new(v["hash"].as_str().unwrap().into())
        ));
        assert!(!verify_derived(&key, &Secret::new("00".repeat(32))));
        assert!(!verify_derived(&key, &Secret::new("00".into())));
        assert_eq!(format!("{key:?}"), "DerivedKey([redacted])");
    }
    assert_eq!(pool.in_flight(), 0);
}
#[test]
fn value_cookie_input_budgets_and_secret_debug() {
    let raw = json!({"schema":1,"token":{"salt":"DUMMY_SALT","hash":"DUMMY_HASH","createdAt":""},"sessions":[{"idHash":"DUMMY_SESSION","createdAt":"","lastSeenAt":""}]});
    let data = AuthData::parse(&serde_json::to_vec(&raw).unwrap()).unwrap();
    let debug = format!("{data:?}");
    assert!(!debug.contains("DUMMY"));
    assert!(!format!("{:?}", Secret::new("DUMMY_SECRET".into())).contains("DUMMY"));
    assert!(matches!(
        AuthData::parse(&vec![b' '; MAX_AUTH_DATA_BYTES + 1]),
        Err(Error::LimitExceeded)
    ));
    let too_many = json!({"schema":1,"token":null,"sessions":vec![json!({"idHash":"","createdAt":"","lastSeenAt":""});MAX_SESSIONS+1]});
    assert!(matches!(
        AuthData::parse(&serde_json::to_vec(&too_many).unwrap()),
        Err(Error::LimitExceeded)
    ));
    assert!(CookieName::new("bad; injected=value").is_err());
    assert!(
        CookieName::default()
            .parse(Some(&"x".repeat(MAX_COOKIE_BYTES + 1)))
            .is_none()
    );
    assert_eq!(
        CookieName::default().build_set(&Secret::new("日".repeat(MAX_COOKIE_BYTES / 3)), false),
        Err(Error::LimitExceeded)
    );
    let random = random_secret().unwrap();
    assert_eq!(random.expose().len(), 32);
    assert!(
        random
            .expose()
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
    );
    assert_eq!(random_salt().unwrap().len(), 16);
}
