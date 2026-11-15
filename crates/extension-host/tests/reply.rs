#![cfg(feature = "json")]
use serde_json::{Value, json};
use sodashitsu_extension_host::{
    flow::{Delivery, Enqueued, OUT_QUEUE_BYTES, OUT_QUEUE_LINES, Outbox},
    lines::LineItem,
    reply,
    request::{Decoded, RequestDecoder, RequestError, parse_request},
};
use sodashitsu_protocol::json::{Error, Limits};
fn value(line: reply::ReplyLine) -> Value {
    serde_json::from_str(line.as_str()).unwrap()
}
#[test]
fn standard_reply_ids_values_and_missing_or_null_results() {
    let r = parse_request(r#"{"method":"m","id":18446744073709551615}"#).unwrap();
    let result = json!({"text":"操😀\n\0","integer":9_007_199_254_740_993u64,"float":-0.0});
    let line = reply::success(r.id(), Some(result.clone()))
        .unwrap()
        .unwrap();
    assert!(!line.as_str().contains('\n'));
    let wire = value(line);
    assert_eq!(wire["id"].as_u64(), Some(u64::MAX));
    assert_eq!(wire["result"], result);
    assert!(
        value(reply::success(r.id(), None).unwrap().unwrap())
            .get("result")
            .is_none()
    );
    assert!(value(reply::success(r.id(), Some(Value::Null)).unwrap().unwrap())["result"].is_null());
    let no_id = parse_request(r#"{"method":"m"}"#).unwrap();
    assert!(
        reply::success(no_id.id(), Some(json!(1)))
            .unwrap()
            .is_none()
    );
    assert!(reply::failure(None, "code", "message").unwrap().is_none());
}
#[test]
fn business_and_unassociated_errors_use_standard_serializer() {
    let r = parse_request(r#"{"method":"m","id":"id😀"}"#).unwrap();
    let line = reply::failure(r.id(), "business", "message\n操😀")
        .unwrap()
        .unwrap();
    assert!(!format!("{line:?}").contains("message"));
    assert_eq!(
        value(line),
        json!({"type":"ext.result","id":"id😀","ok":false,"error":{"code":"business","message":"message\n操😀"}})
    );
    for error in [
        RequestError::InvalidJson,
        RequestError::Shape,
        RequestError::Handler,
        RequestError::TooLong,
    ] {
        assert_eq!(
            value(reply::bad_line(error).unwrap()),
            json!({"type":"ext.error","code":error.code(),"message":error.message()})
        );
    }
}
#[test]
fn native_output_limit_is_exact_and_lf_charged_once() {
    let r = parse_request(r#"{"method":"m","id":1}"#).unwrap();
    let result = json!({"a":"\n\t😀"});
    let text = reply::success(r.id(), Some(result.clone()))
        .unwrap()
        .unwrap()
        .into_string();
    let limits = Limits {
        output_bytes: text.len(),
        ..reply::outbound_limits()
    };
    assert_eq!(
        reply::success_with_limits(r.id(), Some(result.clone()), limits)
            .unwrap()
            .unwrap()
            .as_str(),
        text
    );
    assert_eq!(
        reply::success_with_limits(
            r.id(),
            Some(result),
            Limits {
                output_bytes: text.len() - 1,
                ..limits
            }
        )
        .unwrap_err(),
        Error::OutputLimit
    );
    let line = reply::success(r.id(), Some(Value::String("x".repeat(5 * 1024 * 1024))))
        .unwrap()
        .unwrap();
    let bytes = line.as_str().len();
    assert!(bytes > 4 * 1024 * 1024);
    assert!(bytes < OUT_QUEUE_BYTES);
    let mut queue = Outbox::default();
    assert_eq!(line.enqueue_required(&mut queue).unwrap(), Enqueued::Queued);
    assert_eq!(queue.stats().bytes, bytes + 1);
}
#[test]
fn output_failure_leaves_counter_and_queue_untouched() {
    let mut decoder = RequestDecoder::default();
    let item = LineItem::Line {
        text: r#"{"method":"unknown","id":"id"}"#.into(),
        bytes: 30,
    };
    let Decoded::Request(r) = decoder.decode_line(&item) else {
        panic!("valid")
    };
    let mut queue = Outbox::default();
    reply::failure(r.id(), "unsupported", "unknown method")
        .unwrap()
        .unwrap()
        .enqueue_required(&mut queue)
        .unwrap();
    let before = queue.stats();
    assert_eq!(
        reply::success_with_limits(
            r.id(),
            Some(json!([1])),
            Limits {
                output_bytes: 1,
                ..reply::outbound_limits()
            }
        )
        .unwrap_err(),
        Error::OutputLimit
    );
    assert_eq!(queue.stats(), before);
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
#[test]
fn structural_limits_and_payload_debug_remain_bounded() {
    let r = parse_request(r#"{"method":"m","id":"private-id"}"#).unwrap();
    assert_eq!(
        reply::success_with_limits(
            r.id(),
            Some(json!([0, 1, 2])),
            Limits {
                max_nodes: 4,
                ..reply::outbound_limits()
            }
        )
        .unwrap_err(),
        Error::NodeLimit
    );
    let line = reply::success(r.id(), Some(json!({"secret":"private-body"})))
        .unwrap()
        .unwrap();
    assert!(!format!("{line:?}").contains("private"));
}
