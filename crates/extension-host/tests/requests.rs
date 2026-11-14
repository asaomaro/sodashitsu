#![cfg(feature = "json")]
use serde_json::{Value, json};
use sodashitsu_extension_host::{
    lines::LineItem,
    request::{Decoded, RequestDecoder, RequestError, parse_request},
};
fn fixture() -> Value {
    serde_json::from_str(include_str!("../../../fixtures/extensions/requests.json")).unwrap()
}
fn error_value(e: RequestError) -> Value {
    json!({"type":"ext.error","code":e.code(),"message":e.message()})
}
#[test]
fn all_original_header_decisions() {
    let f = fixture();
    let cases = f["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 85);
    for c in cases {
        let actual = match parse_request(c["text"].as_str().unwrap()) {
            Err(e) => json!({"ok":false,"code":e.code(),"message":e.message()}),
            Ok(r) => {
                let id = r.id().map(|id| match id.number() {
                    Some(n) => json!({"kind":"number","bits":format!("{:016x}",n.to_bits())}),
                    None => json!({"kind":"string","utf16":id.string().unwrap().units()}),
                });
                json!({"ok":true,"methodUtf16":r.method().units(),"id":id,"paramsPresent":r.params().is_some()})
            }
        };
        assert_eq!(actual, c["expected"], "{}", c["caseId"]);
    }
}
#[test]
fn all_original_counter_steps() {
    let f = fixture();
    let traces = f["traces"].as_array().unwrap();
    assert_eq!(traces.len(), 4);
    for (ti, t) in traces.iter().enumerate() {
        let mut decoder = RequestDecoder::default();
        let mut invoked = 0;
        let ops = t["ops"].as_array().unwrap();
        let expected = t["expected"].as_array().unwrap();
        assert_eq!(ops.len(), expected.len());
        for (i, (op, want)) in ops.iter().zip(expected).enumerate() {
            let source = &op["item"];
            let bytes = source["bytes"].as_u64().unwrap_or(0) as usize;
            let item = match source["kind"].as_str().unwrap() {
                "line" => LineItem::Line {
                    text: source["text"].as_str().unwrap().into(),
                    bytes,
                },
                "too_long" => LineItem::TooLong { bytes },
                "bad_utf8" => LineItem::BadUtf8 { bytes },
                kind => panic!("{kind}"),
            };
            let error = match decoder.decode_line(&item) {
                Decoded::Fault(f) => {
                    assert_eq!(f.stop_required, decoder.stopped());
                    Some(error_value(f.error))
                }
                Decoded::Stopped => None,
                Decoded::Request(_) => {
                    invoked += 1;
                    if op["throw"] == true {
                        Some(error_value(decoder.handler_failed().error))
                    } else {
                        None
                    }
                }
            };
            assert_eq!(
                json!({"badLines":decoder.bad_lines(),"stopped":decoder.stopped(),"invoked":invoked,"error":error}),
                *want,
                "trace{ti} step{i}"
            );
        }
    }
}
#[test]
fn params_borrow_and_keep_unnormalized_payload() {
    let text = String::from(r#"{"method":"m","params":{"x":1,"x":1e400,"s":"\ud800"}}"#);
    let request = parse_request(&text).unwrap();
    let raw = request.params().unwrap().as_str();
    assert_eq!(raw, r#"{"x":1,"x":1e400,"s":"\ud800"}"#);
    let start = text.as_ptr() as usize;
    assert!((start..start + text.len()).contains(&(raw.as_ptr() as usize)));
}
#[test]
fn stopped_never_resets_or_overflows() {
    let mut decoder = RequestDecoder::default();
    for _ in 0..20 {
        decoder.handler_failed();
    }
    let item = LineItem::Line {
        text: r#"{"method":"m"}"#.into(),
        bytes: 14,
    };
    assert!(matches!(decoder.decode_line(&item), Decoded::Stopped));
    for _ in 0..100 {
        assert!(decoder.handler_failed().stop_required);
    }
    assert_eq!(decoder.bad_lines(), 20);
}
