//! Pure production RPC exercise; no filesystem, processes or service authority.
use serde_json::{Value, json};
use sodashitsu_extension_host::{
    flow::{Enqueued, Outbox},
    lines::LineItem,
    reply,
    request::{Decoded, RequestDecoder, RequestError, parse_request},
};
use sodashitsu_protocol::json::{self as native, Error, Limits};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let request = parse_request(
        r#"{"method":"fixture.echo","id":9007199254740993,"params":{"value":"操舵室😀"}}"#,
    )?;
    assert_eq!(
        request.id().unwrap().as_value().as_u64(),
        Some(9_007_199_254_740_993)
    );
    let line = reply::success(
        request.id(),
        request.params().unwrap().get("value").cloned(),
    )?
    .unwrap();
    let value = native::parse(line.as_str().as_bytes(), Limits::default())?;
    assert_eq!(value["result"], "操舵室😀");
    assert_eq!(value["id"].as_u64(), Some(9_007_199_254_740_993));
    let bytes = line.as_str().len();
    let mut queue = Outbox::default();
    assert_eq!(line.enqueue_required(&mut queue)?, Enqueued::Queued);
    assert_eq!(queue.stats().bytes, bytes + 1);
    queue.ack_front().unwrap();
    let notification = parse_request(r#"{"method":"fixture.echo"}"#)?;
    assert!(reply::success(notification.id(), Some(Value::Null))?.is_none());
    let missing = reply::success(request.id(), None)?.unwrap();
    let null = reply::success(request.id(), Some(Value::Null))?.unwrap();
    assert!(
        native::parse(missing.as_str().as_bytes(), Limits::default())?
            .get("result")
            .is_none()
    );
    assert_eq!(
        native::parse(null.as_str().as_bytes(), Limits::default())?["result"],
        Value::Null
    );
    let error = reply::failure(request.id(), "denied", "fixture failure")?.unwrap();
    assert_eq!(
        native::parse(error.as_str().as_bytes(), Limits::default())?["ok"],
        false
    );
    assert!(matches!(
        reply::success_with_limits(
            request.id(),
            Some(json!("x".repeat(1024))),
            Limits {
                output_bytes: 256,
                ..Limits::default()
            }
        ),
        Err(Error::OutputLimit)
    ));
    assert_eq!(queue.stats().bytes, 0);
    let mut decoder = RequestDecoder::default();
    let bad = LineItem::Line {
        text: "{".into(),
        bytes: 1,
    };
    assert!(matches!(decoder.decode_line(&bad), Decoded::Fault(_)));
    let good = LineItem::Line {
        text: r#"{"method":"fixture.echo"}"#.into(),
        bytes: 25,
    };
    assert!(matches!(decoder.decode_line(&good), Decoded::Request(_)));
    assert_eq!(decoder.bad_lines(), 0);
    for n in 1..=20 {
        match decoder.decode_line(&bad) {
            Decoded::Fault(f) => {
                assert_eq!(f.error, RequestError::InvalidJson);
                assert_eq!(f.stop_required, n == 20);
            }
            _ => panic!("bad-line counter"),
        }
    }
    assert!(matches!(decoder.decode_line(&good), Decoded::Stopped));
    for text in [
        r#"{"method":"m","method":"n"}"#,
        r#"{"method":"m","params":{"x":1e400}}"#,
        r#"{"method":"m","id":"\ud800"}"#,
        r#"{"method":"m","params":null}"#,
    ] {
        assert!(parse_request(text).is_err());
    }
    println!(
        "native RPC smoke: pass (owned values/integer/Unicode/reply/notification/queue/limits/reset/stop)"
    );
    Ok(())
}
