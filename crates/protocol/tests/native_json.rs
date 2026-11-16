#![cfg(feature = "json")]
use serde_json::{Value, json};
use sodashitsu_protocol::json::{
    self as native, DEFAULT_INPUT_BYTES, Error, Limits, MAX_DEPTH, MAX_INPUT_BYTES, MAX_NODES,
    MAX_OUTPUT_BYTES,
};
#[test]
fn standard_values_unicode_escape_keys_and_integer_boundaries_roundtrip() {
    let value = json!({"null":null,"bool":true,"integer":u64::MAX,"negative":i64::MIN,
        "text":"\u{feff}日本語😀\n\r\t\0\"\\","__proto__":{"a":1},"$serde_json::private::RawValue":"{}",
        "array":[0,"a",false,null,{}]});
    let wire = native::encode(&value, Limits::default()).unwrap();
    assert_eq!(
        native::parse(wire.as_bytes(), Limits::default()).unwrap(),
        value
    );
    assert!(!wire.contains('\n'));
    assert!(!wire.contains('\0'));
    let parsed = native::parse(
        b"[18446744073709551615,-9223372036854775808]",
        Limits::default(),
    )
    .unwrap();
    assert_eq!(parsed[0].as_u64(), Some(u64::MAX));
    assert_eq!(parsed[1].as_i64(), Some(i64::MIN));
    let private = native::parse(
        br#"{"$serde_json::private::RawValue":"{}","__proto__":7}"#,
        Limits::default(),
    )
    .unwrap();
    assert_eq!(private["$serde_json::private::RawValue"], "{}");
    assert_eq!(private["__proto__"], 7);
}
#[test]
fn f64_bits_including_negative_zero_survive_roundtrip() {
    for number in [
        -0.0,
        0.0,
        0.5544344855730212,
        0.1,
        f64::MIN_POSITIVE,
        f64::MAX,
        f64::from_bits(1),
    ] {
        let value = Value::from(number);
        let text = native::encode(&value, Limits::default()).unwrap();
        let read = native::parse(text.as_bytes(), Limits::default()).unwrap();
        assert_eq!(
            read.as_f64().unwrap().to_bits(),
            number.to_bits(),
            "{number}"
        );
    }
}
#[test]
fn malformed_and_nonstandard_json_is_rejected_without_input_leak() {
    for bytes in [
        b"private-value".as_slice(),
        b"",
        b"[",
        b"0 0",
        b"NaN",
        b"Infinity",
        b"1e400",
        b"\xff",
        b"\"\xff\"",
        b"\xef\xbb\xbf{}",
        br#""\ud800""#,
        br#""\udc00""#,
    ] {
        let error = native::parse(bytes, Limits::default()).unwrap_err();
        assert_eq!(error, Error::InvalidJson);
        assert!(!format!("{error:?} {error}").contains("private-value"));
    }
    assert_eq!(
        native::parse(br#""\ud83d\ude00""#, Limits::default()).unwrap(),
        "😀"
    );
}
#[test]
fn decoded_duplicate_object_keys_are_rejected() {
    for text in [
        r#"{"a":0,"a":1}"#,
        r#"{"a":0,"\u0061":1}"#,
        r#"{"nested":{"private-key":1,"private-key":2}}"#,
        r#"{"":0,"":1}"#,
    ] {
        let error = native::parse(text.as_bytes(), Limits::default()).unwrap_err();
        assert_eq!(error, Error::DuplicateKey);
        assert!(!error.to_string().contains("private-key"));
    }
}
fn nested(depth: usize) -> Value {
    let mut value = Value::Null;
    for _ in 1..depth {
        value = Value::Array(vec![value]);
    }
    value
}
#[test]
fn depth_and_nodes_apply_during_parse_and_to_existing_values() {
    let limits = Limits {
        max_depth: MAX_DEPTH,
        ..Limits::default()
    };
    let value = nested(MAX_DEPTH);
    let text = native::encode(&value, limits).unwrap();
    assert_eq!(native::parse(text.as_bytes(), limits).unwrap(), value);
    let value = nested(MAX_DEPTH + 1);
    assert_eq!(native::encode(&value, limits), Err(Error::DepthLimit));
    let text = serde_json::to_vec(&value).unwrap();
    assert_eq!(native::parse(&text, limits), Err(Error::DepthLimit));
    let limits = Limits {
        max_nodes: 3,
        ..Limits::default()
    };
    for text in [b"[0,1]".as_slice(), b"{\"a\":0,\"b\":1}"] {
        let v = native::parse(text, limits).unwrap();
        assert!(native::encode(&v, limits).is_ok());
    }
    for text in [b"[0,1,2]".as_slice(), b"{\"a\":0,\"b\":1,\"c\":2}"] {
        assert_eq!(native::parse(text, limits), Err(Error::NodeLimit));
    }
    assert_eq!(
        native::encode(&json!([0, 1, 2]), limits),
        Err(Error::NodeLimit)
    );
    // A post-materialization check would see InvalidJson, rather than stopping
    // before constructing the next value while a later invalid tail is unread.
    assert_eq!(
        native::parse(b"[0,1,private-invalid-tail", limits),
        Err(Error::NodeLimit)
    );
}
#[test]
fn hard_node_limit_stops_before_a_large_tail_is_parsed() {
    let mut text = String::from("[");
    text.push_str(&"0,".repeat(MAX_NODES));
    text.push_str("private-invalid-tail");
    assert_eq!(
        native::parse(text.as_bytes(), Limits::default()),
        Err(Error::NodeLimit)
    );
    let exact = Value::Array(vec![Value::Null; MAX_NODES - 1]);
    assert!(native::encode(&exact, Limits::default()).is_ok());
    let over = Value::Array(vec![Value::Null; MAX_NODES]);
    assert_eq!(
        native::encode(&over, Limits::default()),
        Err(Error::NodeLimit)
    );
}
#[test]
fn input_and_output_exact_and_over_budgets() {
    let mut input = vec![b' '; DEFAULT_INPUT_BYTES];
    input[0] = b'0';
    assert_eq!(native::parse(&input, Limits::default()).unwrap(), 0);
    input.push(b' ');
    assert_eq!(
        native::parse(&input, Limits::default()),
        Err(Error::InputLimit)
    );
    let explicit = Limits {
        input_bytes: MAX_INPUT_BYTES,
        ..Limits::default()
    };
    assert_eq!(native::parse(&input, explicit).unwrap(), 0);
    input.resize(MAX_INPUT_BYTES, b' ');
    assert_eq!(native::parse(&input, explicit).unwrap(), 0);
    input.push(b' ');
    assert_eq!(native::parse(&input, explicit), Err(Error::InputLimit));
    let limits = Limits {
        input_bytes: 2,
        output_bytes: 2,
        ..Limits::default()
    };
    assert_eq!(native::parse(b"42", limits).unwrap(), 42);
    assert_eq!(native::parse(b"42 ", limits), Err(Error::InputLimit));
    assert_eq!(native::encode(&json!(42), limits).unwrap(), "42");
    assert_eq!(native::encode(&json!(420), limits), Err(Error::OutputLimit));
    let escaped = json!("\n\n");
    let text = native::encode(&escaped, Limits::default()).unwrap();
    let exact = Limits {
        output_bytes: text.len(),
        ..Limits::default()
    };
    assert_eq!(native::encode(&escaped, exact).unwrap(), text);
    assert_eq!(
        native::encode(
            &escaped,
            Limits {
                output_bytes: exact.output_bytes - 1,
                ..exact
            }
        ),
        Err(Error::OutputLimit)
    );
    let big = Value::String("x".repeat(MAX_OUTPUT_BYTES - 2));
    let text = native::encode(&big, Limits::default()).unwrap();
    assert_eq!(text.len(), MAX_OUTPUT_BYTES);
    assert!(text.capacity() <= MAX_OUTPUT_BYTES);
    assert_eq!(
        native::encode(
            &Value::String("x".repeat(MAX_OUTPUT_BYTES - 1)),
            Limits::default()
        ),
        Err(Error::OutputLimit)
    );
    let key = "x".repeat(100);
    assert_eq!(
        native::encode(
            &json!({key:0}),
            Limits {
                output_bytes: 10,
                ..Limits::default()
            }
        ),
        Err(Error::OutputLimit)
    );
}
#[test]
fn invalid_limits_are_explicit_for_parse_and_encode() {
    let base = Limits::default();
    for limits in [
        Limits {
            input_bytes: 0,
            ..base
        },
        Limits {
            input_bytes: MAX_INPUT_BYTES + 1,
            ..base
        },
        Limits {
            output_bytes: 0,
            ..base
        },
        Limits {
            output_bytes: MAX_OUTPUT_BYTES + 1,
            ..base
        },
        Limits {
            max_depth: 0,
            ..base
        },
        Limits {
            max_depth: MAX_DEPTH + 1,
            ..base
        },
        Limits {
            max_nodes: 0,
            ..base
        },
        Limits {
            max_nodes: MAX_NODES + 1,
            ..base
        },
    ] {
        assert_eq!(native::parse(b"0", limits), Err(Error::InvalidLimits));
        assert_eq!(native::encode(&json!(0), limits), Err(Error::InvalidLimits));
    }
    let one = Limits {
        max_nodes: 1,
        max_depth: 1,
        ..base
    };
    assert!(native::parse(b"{}", one).is_ok());
    assert_eq!(
        native::parse(
            b"[0]",
            Limits {
                max_nodes: 2,
                ..one
            }
        ),
        Err(Error::DepthLimit)
    );
}

#[test]
fn pure_validation_reports_nodes_without_promising_serialized_size() {
    let limits = Limits::default();
    assert_eq!(native::validate(&json!({"a":[0,1]}), limits).unwrap(), 4);
    let value = json!("\n\n");
    let limits = Limits {
        output_bytes: 3,
        ..limits
    };
    assert_eq!(native::validate(&value, limits).unwrap(), 1);
    assert_eq!(native::encode(&value, limits), Err(Error::OutputLimit));
}
