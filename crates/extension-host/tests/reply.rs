#![cfg(feature = "json-values")]
use sodashitsu_extension_host::{
    flow::{Delivery, Enqueued, OUT_QUEUE_BYTES, OUT_QUEUE_LINES, Outbox},
    lines::LineItem,
    reply,
    request::{Decoded, RequestDecoder, RequestError, parse_request},
};
use sodashitsu_protocol::{
    json_values::{ErrorKind, Limits},
    raw_json::{Utf16String, parse_raw},
};
fn fixture() -> serde_json::Value {
    serde_json::from_str(include_str!(
        "../../../fixtures/extensions/json-values.json"
    ))
    .unwrap()
}
fn units(value: &serde_json::Value) -> Utf16String {
    let raw = format!(
        "\"{}\"",
        value
            .as_array()
            .unwrap()
            .iter()
            .map(|u| format!("\\u{:04x}", u.as_u64().unwrap()))
            .collect::<String>()
    );
    parse_raw(&raw).unwrap().string_utf16(4096).unwrap()
}
#[test]
fn original_response_bytes_match_including_undefined_null_and_ids() {
    let f = fixture();
    let cases = f["replies"].as_array().unwrap();
    assert_eq!(cases.len(), 90);
    for c in cases {
        let request = parse_request(c["request"].as_str().unwrap()).unwrap();
        let line = if c["ok"] == true {
            let result = if c["resultAbsent"] == true {
                None
            } else {
                Some(parse_raw(c["result"].as_str().unwrap()).unwrap())
            };
            reply::success(request.id(), result).unwrap()
        } else {
            let (code, message) = if c["throwKind"] == "error" {
                (
                    Utf16String::from("internal"),
                    Utf16String::from("internal error"),
                )
            } else {
                (units(&c["codeUnits"]), units(&c["messageUnits"]))
            };
            reply::failure(request.id(), &code, &message).unwrap()
        };
        assert_eq!(
            line.as_ref().map(|line| line.as_str()),
            c["expected"].as_str(),
            "{}",
            c["name"]
        );
        if let Some(line) = line {
            assert!(!line.as_str().contains('\n'));
            assert_eq!(line.stats().output_bytes, line.as_str().len());
            assert!(!format!("{line:?}").contains("compat.echo"));
        }
    }
}
#[test]
fn all_original_nonassociated_errors_match() {
    let f = fixture();
    let cases = f["errors"].as_array().unwrap();
    assert_eq!(cases.len(), 9);
    for c in cases {
        let error = match c["name"].as_str().unwrap() {
            "InvalidJson" => RequestError::InvalidJson,
            "NotObject" => RequestError::NotObject,
            "Method" => RequestError::Method,
            "IdNonFinite" => RequestError::IdNonFinite,
            "Id" => RequestError::Id,
            "Params" => RequestError::Params,
            "TooLong" => RequestError::TooLong,
            "BadUtf8" => RequestError::BadUtf8,
            "Handler" => RequestError::Handler,
            _ => panic!("unknown error"),
        };
        assert_eq!(
            reply::bad_line(error).unwrap().as_str(),
            c["expected"].as_str().unwrap()
        );
    }
}
#[test]
fn frame_budget_and_work_are_shared_across_parts() {
    let request = parse_request(r#"{"method":"m","id":"id\n\ud800"}"#).unwrap();
    let result = parse_raw(r#"{"x":-0,"n":1e400}"#).unwrap();
    let line = reply::success(request.id(), Some(result)).unwrap().unwrap();
    let full = line.as_str().to_owned();
    let stats = line.stats();
    let exact = Limits {
        output_bytes: full.len(),
        work_units: stats.work_units,
        scratch_bytes: stats.peak_scratch_bytes,
        ..Limits::outbound()
    };
    assert_eq!(
        reply::success_with_limits(request.id(), Some(result), exact)
            .unwrap()
            .unwrap()
            .as_str(),
        full
    );
    assert_eq!(
        reply::success_with_limits(
            request.id(),
            Some(result),
            Limits {
                output_bytes: full.len() - 1,
                ..exact
            }
        )
        .unwrap_err()
        .0,
        ErrorKind::OutputLimit
    );
    assert_eq!(
        reply::success_with_limits(
            request.id(),
            Some(result),
            Limits {
                work_units: stats.work_units - 1,
                ..exact
            }
        )
        .unwrap_err()
        .0,
        ErrorKind::WorkLimit
    );
    let none = parse_request(r#"{"method":"m"}"#).unwrap();
    assert!(
        reply::success_with_limits(
            none.id(),
            Some(result),
            Limits {
                input_bytes: usize::MAX,
                ..exact
            }
        )
        .unwrap()
        .is_none()
    );
    assert!(
        reply::failure_with_limits(
            none.id(),
            &Utf16String::from("x"),
            &Utf16String::from("x"),
            Limits {
                work_units: 0,
                output_bytes: 0,
                ..exact
            }
        )
        .unwrap()
        .is_none()
    );
}
#[test]
fn outbound_default_accepts_larger_than_request_and_lf_is_charged_once() {
    let request = parse_request(r#"{"method":"m","id":1}"#).unwrap();
    let body = format!("\"{}\"", "x".repeat(5 * 1024 * 1024));
    let raw = parse_raw(&body).unwrap();
    let line = reply::success(request.id(), Some(raw)).unwrap().unwrap();
    assert!(line.as_str().len() > 4 * 1024 * 1024);
    let length = line.as_str().len();
    let mut outbox = Outbox::default();
    assert_eq!(
        line.enqueue_required(&mut outbox).unwrap(),
        Enqueued::Queued
    );
    assert_eq!(outbox.stats().bytes, length + 1);
    assert!(!outbox.front().unwrap().contains('\n'));
    let tiny = reply::bad_line(RequestError::Method).unwrap();
    let payload = tiny.as_str().len();
    assert_eq!(
        reply::bad_line_with_limits(
            RequestError::Method,
            Limits {
                output_bytes: payload - 1,
                ..Limits::outbound()
            }
        )
        .unwrap_err()
        .0,
        ErrorKind::OutputLimit
    );
    assert!(payload < OUT_QUEUE_BYTES);
}
#[test]
fn business_or_serialization_errors_do_not_increment_bad_lines_or_partially_enqueue() {
    let mut decoder = RequestDecoder::default();
    let item = LineItem::Line {
        text: r#"{"method":"unknown","id":"id"}"#.into(),
        bytes: 30,
    };
    let Decoded::Request(request) = decoder.decode_line(&item) else {
        panic!("valid header")
    };
    let mut outbox = Outbox::default();
    let line = reply::failure(
        request.id(),
        &Utf16String::from("not_found"),
        &Utf16String::from("unknown method"),
    )
    .unwrap()
    .unwrap();
    line.enqueue_required(&mut outbox).unwrap();
    assert_eq!(decoder.bad_lines(), 0);
    let before = outbox.stats();
    assert_eq!(
        reply::success_with_limits(
            request.id(),
            Some(parse_raw("[1e20]").unwrap()),
            Limits {
                output_bytes: 1,
                ..Limits::outbound()
            }
        )
        .unwrap_err()
        .0,
        ErrorKind::OutputLimit
    );
    assert_eq!(outbox.stats(), before);
    assert_eq!(decoder.bad_lines(), 0);
    let mut full = Outbox::default();
    for _ in 0..OUT_QUEUE_LINES {
        assert_eq!(
            full.enqueue("{}".into(), Delivery::Required).unwrap(),
            Enqueued::Queued
        );
    }
    assert_eq!(
        reply::bad_line(RequestError::BadUtf8)
            .unwrap()
            .enqueue_required(&mut full)
            .unwrap(),
        Enqueued::StopRequired
    );
    assert!(full.stats().stop_required);
}
