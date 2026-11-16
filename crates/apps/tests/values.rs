use serde_json::{Value, json};
use sodashitsu_apps::{AuthorResult, Error, Id, OperationName, Register, limits};

const ID: &str = "11111111-1111-4111-8111-111111111111";
fn definition(name: &str, schema: Value) -> Value {
    json!({"name":name,"description":"current operation","input_schema":schema})
}
fn register(values: Vec<Value>) -> Value {
    json!({"operations":values})
}
fn result(value: Value) -> Value {
    json!({"call_id":ID,"ok":true,"result":value})
}
fn encoded(value: &Value) -> Vec<u8> {
    serde_json::to_vec(value).unwrap()
}
fn schema(bytes: usize) -> Value {
    let value = json!({"s":"x".repeat(bytes-8)});
    assert_eq!(encoded(&value).len(), bytes);
    value
}

#[test]
fn identities_are_canonical_nonnil_and_never_reused() {
    let a = Id::new().unwrap();
    let b = Id::new().unwrap();
    assert_ne!(a, b);
    assert_eq!(Id::parse(ID).unwrap().to_string(), ID);
    for text in [
        "00000000-0000-0000-0000-000000000000",
        "11111111111141118111111111111111",
        "AAAAAAAA-AAAA-4AAA-8AAA-AAAAAAAAAAAA",
        "bad",
    ] {
        assert_eq!(Id::parse(text), Err(Error::Invalid));
    }
    assert_eq!(Id::from_uuid(uuid::Uuid::nil()), Err(Error::Invalid));
}

#[test]
fn current_register_is_strict_and_empty_operations_are_valid() {
    assert!(
        Register::parse(br#"{"operations":[]}"#)
            .unwrap()
            .operations()
            .is_empty()
    );
    let value = register(vec![definition(
        "counter:increment",
        json!({"type":"object","$ref":"https://example.invalid/no-fetch"}),
    )]);
    let parsed = Register::parse(&encoded(&value)).unwrap();
    assert_eq!(parsed.operations()[0].name().as_str(), "counter:increment");
    assert_eq!(serde_json::to_value(&parsed).unwrap(), value);
    for bad in [
        json!({}),
        json!({"operations":[],"extra":true}),
        json!({"operations":null}),
        register(vec![
            json!({"name":"ok","description":"ok","inputSchema":{}}),
        ]),
        register(vec![definition("ok", json!([]))]),
    ] {
        assert_eq!(Register::from_value(bad).unwrap_err(), Error::Invalid);
    }
}

#[test]
fn bytes_reject_invalid_utf8_duplicate_keys_and_whitespace_overflow() {
    for bytes in [
        &b"\xff"[..],
        br#"{"operations":[],"operations":[]}"#,
        br#"{"operations":[{"name":"a","description":"ok","input_schema":{"x":1,"x":2}}]}"#,
    ] {
        assert_eq!(Register::parse(bytes).unwrap_err(), Error::Invalid);
    }
    let bytes = [
        br#"{"operations":[]}"#.as_slice(),
        vec![b' '; limits::REGISTER_BYTES].as_slice(),
    ]
    .concat();
    assert_eq!(Register::parse(&bytes).unwrap_err(), Error::Limit);
}

#[test]
fn operation_names_and_registration_count_are_bounded_and_unique() {
    for good in ["A0_.:-", "a", "0"] {
        OperationName::parse(good).unwrap();
    }
    OperationName::parse(&"a".repeat(64)).unwrap();
    for bad in ["", "with space", "with/slash", "日本語"] {
        assert_eq!(OperationName::parse(bad).unwrap_err(), Error::Invalid);
    }
    assert_eq!(
        OperationName::parse(&"a".repeat(65)).unwrap_err(),
        Error::Limit
    );
    let values = (0..32)
        .map(|n| definition(&format!("op_{n}"), json!({})))
        .collect::<Vec<_>>();
    assert_eq!(
        Register::from_value(register(values.clone()))
            .unwrap()
            .operations()
            .len(),
        32
    );
    let mut too_many = values;
    too_many.push(definition("op_32", json!({})));
    assert_eq!(
        Register::from_value(register(too_many)).unwrap_err(),
        Error::Limit
    );
    assert_eq!(
        Register::from_value(register(vec![
            definition("a", json!({})),
            definition("a", json!({}))
        ]))
        .unwrap_err(),
        Error::Invalid
    );
}

#[test]
fn descriptions_count_scalars_and_bytes_and_reject_control_or_bidi() {
    let mut value = definition("op", json!({}));
    value["description"] = json!("😀".repeat(500));
    assert_eq!(
        Register::from_value(register(vec![value.clone()]))
            .unwrap()
            .operations()[0]
            .description()
            .chars()
            .count(),
        500
    );
    for text in ["😀".repeat(501), "a".repeat(501)] {
        value["description"] = json!(text);
        assert_eq!(
            Register::from_value(register(vec![value.clone()])).unwrap_err(),
            Error::Limit
        );
    }
    for text in [
        "",
        "bad\ntext",
        "bad\u{0085}text",
        "bad\u{202e}text",
        "bad\u{2066}text",
    ] {
        value["description"] = json!(text);
        assert_eq!(
            Register::from_value(register(vec![value.clone()])).unwrap_err(),
            Error::Invalid
        );
    }
}

#[test]
fn each_schema_has_an_encoded_byte_limit() {
    Register::from_value(register(vec![definition("op", schema(16 * 1024))])).unwrap();
    assert_eq!(
        Register::from_value(register(vec![definition("op", schema(16 * 1024 + 1))])).unwrap_err(),
        Error::Limit
    );
    // Escaping counts toward the encoded byte budget.
    let escaped = json!({"s":"\n".repeat(8190)});
    assert!(encoded(&escaped).len() > 16 * 1024);
    assert_eq!(
        Register::from_value(register(vec![definition("op", escaped)])).unwrap_err(),
        Error::Limit
    );
}

#[test]
fn aggregate_schema_and_whole_registration_budgets_are_separate() {
    let values = (0..4)
        .map(|n| definition(&format!("op{n}"), schema(16 * 1024)))
        .collect::<Vec<_>>();
    let parsed = Register::from_value(register(values.clone())).unwrap();
    assert_eq!(parsed.schema_bytes(), 64 * 1024);
    let mut extra = values.clone();
    extra.push(definition("extra", json!({})));
    assert_eq!(
        Register::from_value(register(extra)).unwrap_err(),
        Error::Limit
    );
    let mut whole = (0..32)
        .map(|n| {
            let mut d = definition(&format!("op{n}"), json!({}));
            d["description"] = json!("😀".repeat(500));
            d
        })
        .collect::<Vec<_>>();
    Register::from_value(register(whole.clone())).unwrap();
    for n in 0..4 {
        whole[n]["input_schema"] = values[n]["input_schema"].clone();
    }
    assert!(encoded(&register(whole.clone())).len() > limits::REGISTER_BYTES);
    assert_eq!(
        Register::from_value(register(whole)).unwrap_err(),
        Error::Limit
    );
}

#[test]
fn registration_depth_and_nodes_are_real_structural_limits() {
    let mut deep = json!({});
    for _ in 0..8 {
        deep = json!({"a":deep});
    }
    assert_eq!(
        Register::from_value(register(vec![definition("op", deep)])).unwrap_err(),
        Error::Limit
    );
    let wide = json!({"a":vec![Value::Null;4096]});
    assert!(encoded(&wide).len() < limits::REGISTER_BYTES);
    assert_eq!(
        Register::from_value(register(vec![definition("op", wide)])).unwrap_err(),
        Error::Limit
    );
}

#[test]
fn author_result_preserves_integer_extremes_and_null() {
    let parsed=AuthorResult::parse(format!(r#"{{"call_id":"{ID}","ok":true,"result":{{"u":18446744073709551615,"i":-9223372036854775808}}}}"#).as_bytes()).unwrap();
    assert!(parsed.ok());
    assert_eq!(parsed.call_id().to_string(), ID);
    assert_eq!(parsed.result().unwrap()["u"].as_u64(), Some(u64::MAX));
    assert_eq!(parsed.result().unwrap()["i"].as_i64(), Some(i64::MIN));
    assert_eq!(
        AuthorResult::from_value(result(Value::Null))
            .unwrap()
            .result(),
        Some(&Value::Null)
    );
    let failure = AuthorResult::from_value(
        json!({"call_id":ID,"ok":false,"error":"author failed\nafter a partial effect"}),
    )
    .unwrap();
    assert!(!failure.ok());
    assert!(failure.result().is_none());
    assert!(failure.error().unwrap().contains("partial"));
}

#[test]
fn author_result_has_strict_exclusive_fields_and_current_identity() {
    for bad in [
        json!({"callId":ID,"ok":true,"result":null}),
        json!({"call_id":ID,"ok":true}),
        json!({"call_id":ID,"ok":false,"error":""}),
        json!({"call_id":ID,"ok":true,"result":null,"error":"unexpected"}),
        json!({"call_id":ID,"ok":false,"error":"bad","result":null}),
        json!({"call_id":"00000000-0000-0000-0000-000000000000","ok":true,"result":null}),
        json!({"call_id":ID,"ok":"true","result":null}),
    ] {
        assert_eq!(AuthorResult::from_value(bad).unwrap_err(), Error::Invalid);
    }
    assert_eq!(
        AuthorResult::parse(
            format!(r#"{{"call_id":"{ID}","ok":true,"result":{{"x":1,"x":2}}}}"#).as_bytes()
        )
        .unwrap_err(),
        Error::Invalid
    );
    assert_eq!(
        AuthorResult::from_value(json!({"call_id":ID,"ok":false,"error":"😀".repeat(501)}))
            .unwrap_err(),
        Error::Limit
    );
}

#[test]
fn author_result_limits_include_the_envelope_and_real_structure() {
    let overhead = encoded(&result(json!(""))).len();
    let exact = result(json!("x".repeat(limits::RESULT_BYTES - overhead)));
    assert_eq!(
        AuthorResult::parse(&encoded(&exact))
            .unwrap()
            .encoded_bytes(),
        limits::RESULT_BYTES
    );
    assert_eq!(
        AuthorResult::from_value(result(json!(
            "x".repeat(limits::RESULT_BYTES - overhead + 1)
        )))
        .unwrap_err(),
        Error::Limit
    );
    let mut deep = Value::Null;
    for _ in 0..16 {
        deep = json!([deep]);
    }
    assert_eq!(
        AuthorResult::from_value(result(deep)).unwrap_err(),
        Error::Limit
    );
    assert_eq!(
        AuthorResult::from_value(result(json!(vec![Value::Null; 16384]))).unwrap_err(),
        Error::Limit
    );
}

#[test]
fn debug_never_exposes_author_schema_description_error_or_result() {
    let secret = "private-author-material";
    let mut d = definition("private-name", json!({"private":secret}));
    d["description"] = json!(secret);
    let r = Register::from_value(register(vec![d])).unwrap();
    for text in [
        format!("{r:?}"),
        format!("{:?}", r.operations()[0]),
        format!("{:?}", r.operations()[0].name()),
        format!(
            "{:?}",
            AuthorResult::from_value(result(json!(secret))).unwrap()
        ),
        format!(
            "{:?}",
            AuthorResult::from_value(json!({"call_id":ID,"ok":false,"error":secret})).unwrap()
        ),
    ] {
        assert!(!text.contains(secret));
        assert!(!text.contains("private-name"));
    }
}
