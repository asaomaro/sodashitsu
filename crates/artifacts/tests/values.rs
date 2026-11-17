use serde_json::{Value, json};
use sodashitsu_artifacts::{Close, Error, Id, Kind, Open, RelativePath, Stamp, Token, limits};
const ID: &str = "11111111-1111-4111-8111-111111111111";
fn open() -> Value {
    json!({"pane_id":ID,"instance_id":ID,"path":"out/作品.html","kind":"html","stamp":{"size":"5","device":"18446744073709551615","inode":"9007199254740993","modified_seconds":"-9223372036854775808","modified_nanos":999999999}})
}
#[test]
fn exact_stamp_roundtrips_large_integers_and_signed_time() {
    let value = open();
    let parsed = Open::parse(&serde_json::to_vec(&value).unwrap()).unwrap();
    assert_eq!(serde_json::to_value(&parsed).unwrap(), value);
    assert_eq!(parsed.stamp().device(), u64::MAX);
    assert_eq!(parsed.stamp().inode(), 9_007_199_254_740_993);
    assert_eq!(parsed.stamp().modified_seconds(), i64::MIN);
    assert_eq!(parsed.stamp().modified_nanos(), 999_999_999);
    assert_eq!(parsed.stamp().size(), 5);
    assert_eq!(parsed.path().as_str(), "out/作品.html");
    assert_eq!(parsed.pane_id().to_string(), ID);
    assert_eq!(
        parsed.instance_id().as_uuid(),
        Id::parse(ID).unwrap().as_uuid()
    );
}
#[test]
fn current_open_has_exact_required_fields_and_no_old_aliases() {
    let value = open();
    for field in ["pane_id", "instance_id", "path", "kind", "stamp"] {
        let mut bad = value.clone();
        bad.as_object_mut().unwrap().remove(field);
        assert_eq!(Open::from_value(bad).unwrap_err(), Error::Invalid);
        let mut bad = value.clone();
        bad[field] = Value::Null;
        assert_eq!(Open::from_value(bad).unwrap_err(), Error::Invalid);
    }
    for key in ["owner", "run_id", "paneId", "mtimeMs", "extra"] {
        let mut bad = value.clone();
        bad[key] = json!("secret");
        assert_eq!(Open::from_value(bad).unwrap_err(), Error::Invalid);
    }
    for field in [
        "size",
        "device",
        "inode",
        "modified_seconds",
        "modified_nanos",
    ] {
        let mut bad = value.clone();
        bad["stamp"].as_object_mut().unwrap().remove(field);
        assert_eq!(Open::from_value(bad).unwrap_err(), Error::Invalid);
    }
    let mut bad = value;
    bad["stamp"]["mtimeMs"] = json!(0);
    assert_eq!(Open::from_value(bad).unwrap_err(), Error::Invalid);
}
#[test]
fn filesystem_unsigned_integers_require_canonical_exact_decimal_strings() {
    for field in ["size", "device", "inode"] {
        for input in [
            json!(0),
            json!(1.0),
            json!(false),
            json!(null),
            json!(""),
            json!("-0"),
            json!("-1"),
            json!("+1"),
            json!("01"),
            json!("1e3"),
            json!(" 1"),
            json!("1\n"),
            json!("18446744073709551616"),
        ] {
            let mut bad = open();
            bad["stamp"][field] = input;
            assert_eq!(
                Open::from_value(bad).unwrap_err(),
                Error::Invalid,
                "{field}"
            );
        }
    }
    for field in ["size", "device", "inode"] {
        let mut good = open();
        good["stamp"][field] = json!("0");
        assert!(Open::from_value(good).is_ok());
    }
}
#[test]
fn filesystem_signed_seconds_and_nanos_have_exact_ranges() {
    for input in [
        json!(0),
        json!("-0"),
        json!("+1"),
        json!("00"),
        json!("-01"),
        json!("9223372036854775808"),
        json!("-9223372036854775809"),
    ] {
        let mut bad = open();
        bad["stamp"]["modified_seconds"] = input;
        assert_eq!(Open::from_value(bad).unwrap_err(), Error::Invalid);
    }
    for input in [
        json!(-1),
        json!(1.0),
        json!(1000000000u64),
        json!(u64::MAX),
        json!("1"),
        json!(null),
    ] {
        let mut bad = open();
        bad["stamp"]["modified_nanos"] = input;
        assert_eq!(Open::from_value(bad).unwrap_err(), Error::Invalid);
    }
    for input in ["0", "-1", "9223372036854775807"] {
        let mut good = open();
        good["stamp"]["modified_seconds"] = json!(input);
        good["stamp"]["modified_nanos"] = json!(0);
        assert!(Open::from_value(good).is_ok());
    }
}
#[test]
fn file_size_budget_is_inclusive_and_independent_from_integer_range() {
    assert!(Stamp::new(limits::FILE_BYTES, u64::MAX, u64::MAX, i64::MAX, 0).is_ok());
    assert_eq!(
        Stamp::new(limits::FILE_BYTES + 1, 0, 0, 0, 0),
        Err(Error::Limit)
    );
    let mut bad = open();
    bad["stamp"]["size"] = json!((limits::FILE_BYTES + 1).to_string());
    assert_eq!(Open::from_value(bad).unwrap_err(), Error::Limit);
    assert_eq!(Stamp::new(0, 0, 0, 0, 1000000000), Err(Error::Invalid));
}
#[test]
fn pane_and_instance_ids_are_canonical_nonnil_full_uuids() {
    for text in [
        "00000000-0000-0000-0000-000000000000",
        "1111",
        "11111111111141118111111111111111",
        "AAAAAAAA-AAAA-4AAA-8AAA-AAAAAAAAAAAA",
        "bad",
    ] {
        assert_eq!(Id::parse(text), Err(Error::Invalid));
        for field in ["pane_id", "instance_id"] {
            let mut bad = open();
            bad[field] = json!(text);
            assert_eq!(Open::from_value(bad).unwrap_err(), Error::Invalid);
        }
    }
}
#[test]
fn relative_paths_reject_normalization_traversal_and_platform_prefixes() {
    for text in [
        "",
        "/root",
        "//host/file",
        "a//b",
        "a/",
        "./a",
        "a/./b",
        "a/../b",
        "..",
        "../a",
        "a\\b",
        "C:/file",
        "a\0b",
    ] {
        assert_eq!(RelativePath::parse(text).unwrap_err(), Error::Invalid);
    }
    for text in [
        "a",
        "作品/表示.html",
        ".hidden/file",
        "a..b",
        "a b/c",
        "%2e%2e/literal",
    ] {
        assert_eq!(RelativePath::parse(text).unwrap().as_str(), text);
    }
}
#[test]
fn paths_use_utf8_byte_and_literal_component_budgets() {
    assert!(RelativePath::parse(&"x".repeat(limits::PATH_BYTES)).is_ok());
    assert_eq!(
        RelativePath::parse(&"x".repeat(limits::PATH_BYTES + 1)).unwrap_err(),
        Error::Limit
    );
    assert_eq!(
        RelativePath::parse(&"あ".repeat(limits::PATH_BYTES / 3 + 1)).unwrap_err(),
        Error::Limit
    );
    assert!(RelativePath::parse(&vec!["a"; limits::PATH_COMPONENTS].join("/")).is_ok());
    assert_eq!(
        RelativePath::parse(&vec!["a"; limits::PATH_COMPONENTS + 1].join("/")).unwrap_err(),
        Error::Limit
    );
}
#[test]
fn kind_is_fixed_and_not_a_caller_controlled_mime_header() {
    for (kind, mime) in [
        ("html", Kind::Html.content_type()),
        ("text", Kind::Text.content_type()),
        ("image", Kind::Image.content_type()),
    ] {
        let mut good = open();
        good["kind"] = json!(kind);
        assert_eq!(Open::from_value(good).unwrap().kind().content_type(), mime);
    }
    for kind in [
        json!("svg"),
        json!("text/html"),
        json!("Html"),
        json!("html\r\nx: y"),
        json!(1),
    ] {
        let mut bad = open();
        bad["kind"] = kind;
        assert_eq!(Open::from_value(bad).unwrap_err(), Error::Invalid);
    }
}
#[test]
fn duplicate_decoded_keys_bad_utf8_and_deep_values_are_rejected() {
    let encoded = serde_json::to_string(&open()).unwrap();
    let duplicate = encoded.replacen(
        "\"kind\":\"html\"",
        "\"kind\":\"html\",\"k\\u0069nd\":\"text\"",
        1,
    );
    assert_ne!(duplicate, encoded);
    assert_eq!(
        Open::parse(duplicate.as_bytes()).unwrap_err(),
        Error::Invalid
    );
    assert_eq!(Open::parse(&[255]).unwrap_err(), Error::Invalid);
    let mut bad = open();
    bad["stamp"]["size"] = json!({"a":{"b":{"c":1}}});
    assert_eq!(Open::from_value(bad).unwrap_err(), Error::Limit);
    assert!(Open::parse(&vec![b' '; limits::REQUEST_BYTES + 1]).is_err());
    assert!(Open::from_value(json!(vec![0; limits::REQUEST_NODES + 1])).is_err());
}
#[test]
fn token_is_csprng_256_bits_and_has_strict_url_shape() {
    let a = Token::new().unwrap();
    let b = Token::new().unwrap();
    assert_ne!(a, b);
    assert_eq!(a.expose().len(), 64);
    assert_eq!(Token::parse(a.expose()).unwrap(), a);
    assert_eq!(a.path(), format!("/display-artifacts/{}", a.expose()));
    for text in [
        "a".repeat(63),
        "a".repeat(65),
        "A".repeat(64),
        "g".repeat(64),
        format!("{}/x", "a".repeat(64)),
    ] {
        assert_eq!(Token::parse(&text), Err(Error::Invalid));
    }
}
#[test]
fn close_is_strict_and_unknown_token_ownership_is_left_to_the_runtime() {
    let token = Token::new().unwrap();
    let parsed =
        Close::parse(&serde_json::to_vec(&json!({"token":token.expose()})).unwrap()).unwrap();
    assert_eq!(parsed.token(), &token);
    for value in [
        json!({}),
        json!({"token":null}),
        json!({"token":token.expose(),"owner":"x"}),
        json!([]),
    ] {
        assert!(Close::from_value(value).is_err());
    }
    assert_eq!(
        Close::parse(
            format!(
                "{{\"token\":\"{}\",\"token\":\"{}\"}}",
                token.expose(),
                token.expose()
            )
            .as_bytes()
        )
        .unwrap_err(),
        Error::Invalid
    );
}
#[test]
fn errors_and_debug_do_not_expose_paths_tokens_or_author_content() {
    let mut value = open();
    value["path"] = json!("private-secret-path/file.html");
    let parsed = Open::from_value(value).unwrap();
    let token = Token::new().unwrap();
    let close = Close::from_value(json!({"token":token.expose()})).unwrap();
    let debug = format!("{parsed:?} {:?} {token:?} {close:?}", parsed.path());
    assert!(!debug.contains("private-secret-path"));
    assert!(!debug.contains(token.expose()));
    for error in [
        Error::Invalid,
        Error::Limit,
        Error::Entropy,
        Error::Unsupported,
        Error::Changed,
        Error::Io,
        Error::Busy,
        Error::Cancelled,
        Error::Closed,
        Error::Internal,
    ] {
        assert!(!format!("{error:?} {error}").contains("private-secret-path"));
    }
}
