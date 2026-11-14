#![cfg(feature = "json")]
use sodashitsu_protocol::raw_json::{Kind, ObjectError, TextError, parse_raw};
#[test]
fn syntax_and_root_kinds() {
    for (text, kind) in [
        ("{}", Kind::Object),
        ("[]", Kind::Array),
        ("\"x\"", Kind::String),
        ("1e400", Kind::Number),
        ("true", Kind::Bool),
        ("false", Kind::Bool),
        ("null", Kind::Null),
    ] {
        assert_eq!(parse_raw(text).unwrap().kind(), kind);
    }
    for text in [
        "",
        "nope",
        "01",
        "+1",
        "{} {}",
        "\u{feff}{}",
        "{\"x\":undefined}",
        "{\"x\":1,}",
        "\"bad\nstring\"",
    ] {
        assert!(parse_raw(text).is_err(), "{text:?}");
    }
    assert_eq!(
        parse_raw("1").unwrap().visit_object_fields(|_, _| {}),
        Err(ObjectError::NotObject)
    );
}
#[test]
fn keys_values_and_duplicates_borrow_original_input() {
    let input = String::from(r#"{"method":1,"metho\u0064":"last","\ud800":{"n":1e400}}"#);
    let mut selected = None;
    let mut count = 0;
    parse_raw(&input)
        .unwrap()
        .visit_object_fields(|key, value| {
            count += 1;
            if key.string_matches("method") {
                selected = Some(value);
            }
            let base = input.as_ptr() as usize;
            let pointer = value.as_str().as_ptr() as usize;
            assert!(pointer >= base && pointer + value.as_str().len() <= base + input.len());
        })
        .unwrap();
    assert_eq!(count, 3);
    assert_eq!(selected.unwrap().as_str(), "\"last\"");
}
#[test]
fn utf16_escapes_and_literal_characters_match() {
    let escaped = parse_raw(r#""\"\\\/\b\f\n\r\t\u65e5\ud83d\ude00""#)
        .unwrap()
        .string_utf16(64)
        .unwrap();
    assert_eq!(
        escaped.units(),
        "\"\\/\u{8}\u{c}\n\r\t日😀"
            .encode_utf16()
            .collect::<Vec<_>>()
    );
    assert!(escaped.matches("\"\\/\u{8}\u{c}\n\r\t日😀"));
    let literal = parse_raw("\"日本語😀é\"").unwrap();
    assert!(literal.string_matches("日本語😀é"));
    assert!(!literal.string_matches("日本語😀e"));
    assert_eq!(
        literal
            .string_utf16(64)
            .unwrap()
            .to_string_strict()
            .unwrap(),
        "日本語😀é"
    );
}
#[test]
fn lone_surrogates_are_units_not_replacement_characters() {
    for (text, unit) in [(r#""\ud800""#, 0xd800), (r#""\udfff""#, 0xdfff)] {
        let raw = parse_raw(text).unwrap();
        let value = raw.string_utf16(1).unwrap();
        assert_eq!(value.units(), [unit]);
        assert!(value.to_string_strict().is_err());
        assert!(!raw.string_matches("�"));
    }
}
#[test]
fn utf16_limit_counts_units_and_stops_on_oversized_headers() {
    let text = format!("\"{}\"", "😀".repeat(32));
    assert_eq!(
        parse_raw(&text)
            .unwrap()
            .string_utf16(64)
            .unwrap()
            .units()
            .len(),
        64
    );
    assert_eq!(
        parse_raw(&text).unwrap().string_utf16(63),
        Err(TextError::TooLong)
    );
    let oversized = format!("\"{}\"", "a".repeat(1024 * 1024));
    assert_eq!(
        parse_raw(&oversized).unwrap().string_utf16(64),
        Err(TextError::TooLong)
    );
    assert!(!parse_raw(&oversized).unwrap().string_matches("method"));
    assert!(
        parse_raw("\"\"")
            .unwrap()
            .string_utf16(0)
            .unwrap()
            .units()
            .is_empty()
    );
    assert_eq!(
        parse_raw("0").unwrap().string_utf16(64),
        Err(TextError::NotString)
    );
}
#[test]
fn deeply_nested_raw_json_never_builds_a_recursive_value_tree() {
    let depth = 32768;
    let input = format!("{{\"deep\":{}0{}}}", "[".repeat(depth), "]".repeat(depth));
    let value = parse_raw(&input).unwrap();
    let mut fields = 0;
    value
        .visit_object_fields(|key, raw| {
            assert!(key.string_matches("deep"));
            assert_eq!(raw.kind(), Kind::Array);
            assert_eq!(raw.as_str().len(), depth * 2 + 1);
            fields += 1;
        })
        .unwrap();
    assert_eq!(fields, 1);
}
#[test]
fn debug_does_not_dump_raw_payload() {
    let raw = parse_raw(r#"{"secret":"synthetic-private-text"}"#).unwrap();
    let debug = format!("{raw:?}");
    assert!(debug.contains("Object"));
    assert!(!debug.contains("secret"));
    assert!(!debug.contains("synthetic-private-text"));
}

#[test]
fn array_elements_borrow_deep_raw_values_without_materializing() {
    use sodashitsu_protocol::raw_json::ArrayError;
    let text = format!(
        "[ 1e400,\"\\ud800\",{}0{} ]",
        "[".repeat(32768),
        "]".repeat(32768)
    );
    let raw = parse_raw(&text).unwrap();
    let mut elements = Vec::new();
    raw.visit_array_values(|item| elements.push(item)).unwrap();
    assert_eq!(elements.len(), 3);
    assert_eq!(elements[0].as_str(), "1e400");
    assert_eq!(elements[1].string_utf16(1).unwrap().units(), &[0xd800]);
    let start = text.as_ptr() as usize;
    for item in elements {
        assert!((start..start + text.len()).contains(&(item.as_str().as_ptr() as usize)));
    }
    assert_eq!(
        parse_raw("{}").unwrap().visit_array_values(|_| {}),
        Err(ArrayError::NotArray)
    );
    let mut count = 0;
    parse_raw("[]")
        .unwrap()
        .visit_array_values(|_| count += 1)
        .unwrap();
    assert_eq!(count, 0);
}
#[test]
fn utf16_json_matches_original_stringify() {
    use sodashitsu_protocol::raw_json::Utf16String;
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../fixtures/extensions/config-approval.json"
    ))
    .unwrap();
    let cases = fixture["stringifyCases"].as_array().unwrap();
    assert_eq!(cases.len(), 41);
    for case in cases {
        let string = parse_raw(case["input"].as_str().unwrap())
            .unwrap()
            .string_utf16(65536)
            .unwrap();
        assert_eq!(serde_json::json!(string.units()), case["units"]);
        assert_eq!(string.to_json_string(), case["expected"].as_str().unwrap());
    }
    assert_eq!(
        Utf16String::from("日本語😀").to_json_string(),
        "\"日本語😀\""
    );
}
