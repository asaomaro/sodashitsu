#![cfg(feature = "json-values")]
use sodashitsu_protocol::{
    json_values::{self, ErrorKind, Limits},
    raw_json::parse_raw,
};
fn fixture() -> serde_json::Value {
    serde_json::from_str(include_str!(
        "../../../fixtures/extensions/json-values.json"
    ))
    .unwrap()
}
#[test]
fn original_numeric_bits_and_wire_bytes_match() {
    let fixture = fixture();
    let cases = fixture["numeric"].as_array().unwrap();
    assert_eq!(cases.len(), 4119);
    for c in cases {
        let raw = parse_raw(c["input"].as_str().unwrap()).unwrap();
        let value = json_values::number_semantic(raw).unwrap();
        assert_eq!(
            format!("{:016x}", value.to_bits()),
            c["bits"].as_str().unwrap(),
            "{}",
            c["name"]
        );
        assert_eq!(
            json_values::number(value, Limits::default())
                .unwrap()
                .as_str(),
            c["expected"].as_str().unwrap(),
            "{}",
            c["name"]
        );
    }
    for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(
            json_values::number(value, Limits::default())
                .unwrap()
                .as_str(),
            "null"
        );
    }
    assert_eq!(
        json_values::number_semantic(parse_raw("null").unwrap())
            .unwrap_err()
            .0,
        ErrorKind::ExpectedNumber
    );
}
#[test]
fn original_string_units_and_quote_bytes_match() {
    let f = fixture();
    let cases = f["strings"].as_array().unwrap();
    assert_eq!(cases.len(), 47);
    for c in cases {
        let raw = parse_raw(c["input"].as_str().unwrap()).unwrap();
        let units = raw.string_utf16(4096).unwrap();
        assert_eq!(
            units.units(),
            c["units"]
                .as_array()
                .unwrap()
                .iter()
                .map(|u| u.as_u64().unwrap() as u16)
                .collect::<Vec<_>>()
        );
        let output = json_values::quote(&units, Limits::default()).unwrap();
        assert_eq!(output.as_str(), c["expected"].as_str().unwrap());
        assert_eq!(units.to_json_string(), output.as_str());
        assert!(!format!("{output:?}").contains("日本語"));
        assert_eq!(output.stats().output_bytes, output.as_str().len());
    }
}
#[test]
fn output_and_work_limits_are_atomic_and_do_not_expose_partial_json() {
    let units = parse_raw(r#""\ud800x\n""#)
        .unwrap()
        .string_utf16(64)
        .unwrap();
    let expected = units.to_json_string();
    let limits = Limits {
        output_bytes: expected.len(),
        ..Limits::default()
    };
    assert_eq!(
        json_values::quote(&units, limits).unwrap().as_str(),
        expected
    );
    assert_eq!(
        json_values::quote(
            &units,
            Limits {
                output_bytes: expected.len() - 1,
                ..limits
            }
        )
        .unwrap_err()
        .0,
        ErrorKind::OutputLimit
    );
    assert_eq!(
        json_values::quote(
            &units,
            Limits {
                work_units: 1,
                ..limits
            }
        )
        .unwrap_err()
        .0,
        ErrorKind::WorkLimit
    );
    assert_eq!(
        json_values::number(
            1.0,
            Limits {
                output_bytes: 0,
                ..limits
            }
        )
        .unwrap_err()
        .0,
        ErrorKind::OutputLimit
    );
    assert_eq!(
        json_values::number(
            1.0,
            Limits {
                input_bytes: usize::MAX,
                ..limits
            }
        )
        .unwrap_err()
        .0,
        ErrorKind::InvalidLimits
    );
    assert_eq!(
        json_values::number(
            1.0,
            Limits {
                output_bytes: usize::MAX,
                ..limits
            }
        )
        .unwrap_err()
        .0,
        ErrorKind::InvalidLimits
    );
}
