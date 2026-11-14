#![cfg(feature = "json-values")]
use sodashitsu_protocol::json_values::{ErrorKind, Limits, normalize, normalize_text};
use sodashitsu_protocol::raw_json::parse_raw;
fn fixture() -> serde_json::Value {
    serde_json::from_str(include_str!(
        "../../../fixtures/extensions/json-values.json"
    ))
    .unwrap()
}
#[test]
fn original_values_match_without_changing_wire_order_or_utf16() {
    let fixture = fixture();
    assert_eq!(fixture["containers"].as_array().unwrap().len(), 143);
    for group in ["numeric", "strings", "containers"] {
        for c in fixture[group].as_array().unwrap() {
            let input = c["input"].as_str().unwrap();
            let expected = c["expected"].as_str().unwrap();
            let actual = normalize_text(input, Limits::default())
                .unwrap_or_else(|e| panic!("{}: {e}", c["name"]));
            assert_eq!(actual.as_str(), expected, "{}", c["name"]);
            assert_eq!(
                normalize(parse_raw(input).unwrap(), Limits::default())
                    .unwrap()
                    .as_str(),
                expected,
                "{}",
                c["name"]
            );
            assert_eq!(actual.stats().output_bytes, expected.len());
        }
    }
}
#[test]
fn original_deep_cases_use_flat_call_and_drop_stacks() {
    let f = fixture();
    let cases = f["deep"].as_array().unwrap();
    assert_eq!(cases.len(), 10);
    for c in cases {
        let depth = c["depth"].as_u64().unwrap() as usize;
        let object = c["kind"] == "object";
        let text = format!(
            "{}0{}",
            if object { "{\"x\":" } else { "[" }.repeat(depth),
            if object { "}" } else { "]" }.repeat(depth)
        );
        let out = normalize_text(&text, Limits::default()).unwrap();
        assert_eq!(out.as_str(), text);
        assert_eq!(out.stats().max_depth, depth);
        assert_eq!(out.stats().containers, depth);
        assert!(out.stats().peak_scratch_bytes <= Limits::default().scratch_bytes);
    }
}
#[test]
fn budgets_fail_closed_at_exact_measured_boundaries() {
    let input = r#"{"a":1,"b":[2,3],"a":-0,"1e2":4,"01":5,"1":6}"#;
    let full = normalize_text(input, Limits::default()).unwrap();
    let stats = full.stats();
    let exact = Limits {
        input_bytes: input.len(),
        output_bytes: full.as_str().len(),
        scratch_bytes: stats.peak_scratch_bytes,
        work_units: stats.work_units,
    };
    assert_eq!(
        normalize_text(input, exact).unwrap().as_str(),
        full.as_str()
    );
    for (limits, kind) in [
        (
            Limits {
                input_bytes: input.len() - 1,
                ..exact
            },
            ErrorKind::InputLimit,
        ),
        (
            Limits {
                output_bytes: exact.output_bytes - 1,
                ..exact
            },
            ErrorKind::OutputLimit,
        ),
        (
            Limits {
                scratch_bytes: exact.scratch_bytes - 1,
                ..exact
            },
            ErrorKind::ScratchLimit,
        ),
        (
            Limits {
                work_units: exact.work_units - 1,
                ..exact
            },
            ErrorKind::WorkLimit,
        ),
    ] {
        let error = normalize_text(input, limits).unwrap_err();
        assert_eq!(error.0, kind);
        assert!(!format!("{error:?}").contains("1e2"));
    }
    for bad in ["", "{", "[1,]", "NaN", "\u{feff}{}", "{\"a\":\"\n\"}"] {
        assert_eq!(
            normalize_text(bad, Limits::default()).unwrap_err().0,
            ErrorKind::InvalidJson
        );
    }
}
#[test]
fn wide_duplicates_indices_and_long_prefixes_keep_last_value_first_position() {
    let mut input = String::from("{");
    for i in 0..12000 {
        if i > 0 {
            input.push(',')
        }
        input.push_str(&format!("\"same-prefix-{i:05}\":{i}"));
    }
    input.push_str(",\"1\":-0,\"01\":1,\"4294967295\":2,\"same-prefix-00000\":1e400}");
    let actual = normalize_text(&input, Limits::default()).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(actual.as_str()).unwrap();
    assert_eq!(parsed["same-prefix-00000"], serde_json::Value::Null);
    assert_eq!(parsed["same-prefix-11999"], 11999);
    assert!(
        actual
            .as_str()
            .starts_with("{\"1\":0,\"same-prefix-00000\":null,\"same-prefix-00001\":1")
    );
    assert!(actual.as_str().ends_with("\"01\":1,\"4294967295\":2}"));
}
#[test]
fn output_expansion_hits_bound_and_large_deep_arrays_remain_finite() {
    let input = format!("[{}]", vec!["1e20"; 1000].join(","));
    assert_eq!(
        normalize_text(
            &input,
            Limits {
                output_bytes: input.len(),
                ..Limits::default()
            }
        )
        .unwrap_err()
        .0,
        ErrorKind::OutputLimit
    );
    let depth = 500_000;
    let text = format!("{}0{}", "[".repeat(depth), "]".repeat(depth));
    let result = normalize_text(&text, Limits::default()).unwrap();
    assert_eq!(result.as_str(), text);
    assert_eq!(result.stats().max_depth, depth);
    // This very deep case is a Rust safety/budget test; the original language
    // oracle explicitly covers up to 131072 levels, not this extra depth.
}
