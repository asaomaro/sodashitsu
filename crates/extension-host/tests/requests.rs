#![cfg(feature = "json")]
use serde_json::{Value, json};
use sodashitsu_extension_host::{lines::LineItem, request::*};
fn item(text: &str) -> LineItem {
    LineItem::Line {
        text: text.into(),
        bytes: text.len(),
    }
}
#[test]
fn native_values_and_integer_ids_remain_owned_and_exact() {
    let text = String::from(
        r#"{"method":"m","id":18446744073709551615,"params":{"text":"操舵室😀","integer":9007199254740993}}"#,
    );
    let r = parse_request(&text).unwrap();
    drop(text);
    assert_eq!(r.method(), "m");
    assert_eq!(r.id().unwrap().as_value().as_u64(), Some(u64::MAX));
    assert_eq!(
        r.params().unwrap()["integer"].as_u64(),
        Some(9_007_199_254_740_993)
    );
    assert_eq!(r.params().unwrap()["text"], "操舵室😀");
    assert!(parse_request(r#"{"method":"m"}"#).unwrap().id().is_none());
    assert!(
        parse_request(r#"{"method":"m","params":{}}"#)
            .unwrap()
            .params()
            .is_some()
    );
}
#[test]
fn current_shape_rejects_unknown_duplicate_null_and_bad_types() {
    for (text, error) in [
        ("[]", RequestError::NotObject),
        ("{}", RequestError::Method),
        (r#"{"method":""}"#, RequestError::Method),
        (r#"{"method":0}"#, RequestError::Method),
        (r#"{"method":"m","id":null}"#, RequestError::Id),
        (r#"{"method":"m","id":true}"#, RequestError::Id),
        (r#"{"method":"m","id":""}"#, RequestError::Id),
        (r#"{"method":"m","params":null}"#, RequestError::Params),
        (r#"{"method":"m","params":[]}"#, RequestError::Params),
        (r#"{"method":"m","other":1}"#, RequestError::Shape),
        (r#"{"method":"m","method":"n"}"#, RequestError::InvalidJson),
        (
            r#"{"method":"m","params":{"x":1,"x":2}}"#,
            RequestError::InvalidJson,
        ),
        (r#"{"method":"m","id":1e400}"#, RequestError::InvalidJson),
        (r#"{"method":"m","id":"\ud800"}"#, RequestError::InvalidJson),
    ] {
        assert_eq!(parse_request(text).unwrap_err(), error, "{text}");
    }
}
#[test]
fn headers_use_utf8_characters_and_debug_redacts_all_content() {
    for n in [1, 64] {
        let s = "😀".repeat(n);
        let text = json!({"method":s,"id":s}).to_string();
        assert!(parse_request(&text).is_ok());
    }
    let text = json!({"method":"m","id":"😀".repeat(65)}).to_string();
    assert_eq!(parse_request(&text).unwrap_err(), RequestError::Id);
    let r = parse_request(
        r#"{"method":"private-method","id":"private-id","params":{"token":"private-body"}}"#,
    )
    .unwrap();
    assert!(!format!("{r:?} {:?}", r.id()).contains("private"));
}
#[test]
fn malformed_structurally_large_and_long_input_are_explicit() {
    for text in [
        "{",
        r#"{"method":"m","params":{"s":"\ud800"}}"#,
        "\u{feff}{\"method\":\"m\"}",
    ] {
        assert_eq!(parse_request(text).unwrap_err(), RequestError::InvalidJson);
    }
    let long = " ".repeat(4 * 1024 * 1024 + 1);
    assert_eq!(parse_request(&long).unwrap_err(), RequestError::TooLong);
    let text = format!(
        "{{\"method\":\"m\",\"params\":{{\"x\":{}0{}}}}}",
        "[".repeat(50),
        "]".repeat(50)
    );
    assert_eq!(parse_request(&text).unwrap_err(), RequestError::Limit);
}
#[test]
fn counters_reset_on_valid_requests_and_stop_stays_sticky() {
    let mut d = RequestDecoder::default();
    for _ in 0..19 {
        assert!(matches!(
            d.decode_line(&item("{")),
            Decoded::Fault(Fault {
                stop_required: false,
                ..
            })
        ));
    }
    assert_eq!(d.bad_lines(), 19);
    assert!(matches!(
        d.decode_line(&item(r#"{"method":"unknown"}"#)),
        Decoded::Request(_)
    ));
    assert_eq!(d.bad_lines(), 0);
    assert_eq!(d.handler_failed().error, RequestError::Handler);
    assert_eq!(d.bad_lines(), 1);
    assert!(matches!(
        d.decode_line(&item(r#"{"method":"m","id":1}"#)),
        Decoded::Request(_)
    ));
    assert_eq!(d.bad_lines(), 0);
    for n in 1..=20 {
        let Decoded::Fault(f) = d.decode_line(&LineItem::BadUtf8 { bytes: 1 }) else {
            panic!("fault")
        };
        assert_eq!(f.stop_required, n == 20);
    }
    assert!(matches!(
        d.decode_line(&item(r#"{"method":"m"}"#)),
        Decoded::Stopped
    ));
    for _ in 0..100 {
        assert!(d.handler_failed().stop_required);
    }
    assert_eq!(d.bad_lines(), 20);
}
#[test]
fn transport_errors_have_fixed_codes_without_payload() {
    let mut d = RequestDecoder::default();
    let Decoded::Fault(f) = d.decode_line(&LineItem::TooLong {
        bytes: 4 * 1024 * 1024 + 1,
    }) else {
        panic!("fault")
    };
    assert_eq!(f.error, RequestError::TooLong);
    assert_eq!(f.error.code(), "line_too_long");
    assert_eq!(RequestError::InvalidJson.code(), "bad_line");
    assert_eq!(RequestError::BadUtf8.code(), "bad_line");
    assert_eq!(RequestError::Shape.code(), "bad_request");
    let r = parse_request(r#"{"method":"m","id":-0.0}"#).unwrap();
    assert_eq!(
        r.id().unwrap().as_value().as_f64().unwrap().to_bits(),
        (-0.0f64).to_bits()
    );
    assert_eq!(
        parse_request(r#"{"method":"m","id":-9223372036854775808}"#)
            .unwrap()
            .id()
            .unwrap()
            .as_value(),
        &Value::from(i64::MIN)
    );
}
