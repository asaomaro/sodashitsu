use serde_json::{Value, json};
use sodashitsu_extension_host::{reply, request::parse_request};
use sodashitsu_extension_sdk::{ErrorKind, codec::*};

fn hello() -> Value {
    json!({"type":"ext.hello","v":1,"runId":"9909396f-0463-4099-82af-95ac6815ec65",
        "extension":{"id":"test","scope":"user"},"allow":[],"onUnresponsive":"pass",
        "methods":["ext.features","ext.panes"],"events":["ext.hello","ext.result","ext.error","ext.dropped","ext.panes"],
        "display":{"features":[],"scriptEnabled":false,"limits":{}},
        "limits":{"lineBytes":4194304,"requestsPerSec":50,"inputBytesPerSec":2097152,"outQueueLines":512,"displays":16,"displayBytes":8388608}})
}
#[test]
fn host_producer_roundtrip_preserves_missing_null_and_service_error() {
    let line = RequestLine::new("ext.features", Some(json!({"secret":"日本語"}))).unwrap();
    let request = parse_request(line.as_str()).unwrap();
    assert_eq!(request.method(), "ext.features");
    assert_eq!(request.params().unwrap()["secret"], "日本語");
    for result in [None, Some(Value::Null), Some(json!({"n":u64::MAX}))] {
        let produced = reply::success(request.id(), result.clone())
            .unwrap()
            .unwrap();
        let Message::Reply(read) = decode(produced.as_str().as_bytes()).unwrap() else {
            panic!()
        };
        assert_eq!(read.id(), line.id());
        assert_eq!(read.into_result().unwrap(), result);
    }
    let produced = reply::failure(request.id(), "unsupported", "secret-host-message")
        .unwrap()
        .unwrap();
    let message = decode(produced.as_str().as_bytes()).unwrap();
    assert!(!format!("{message:?}").contains("secret"));
    let Message::Reply(read) = message else {
        panic!()
    };
    let error = read.into_result().unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Business);
    assert_eq!(error.service().unwrap().message(), "secret-host-message");
    assert!(!format!("{error:?} {error}").contains("secret"));
    assert!(!format!("{line:?}").contains("secret"));
    assert_ne!(line.id(), RequestLine::new("ext.panes", None).unwrap().id());
}
#[test]
fn direction_limits_accept_host_large_reply_but_keep_requests_at_four_mib() {
    let request = RequestLine::new("ext.panes", None).unwrap();
    let native = parse_request(request.as_str()).unwrap();
    let empty = reply::success(native.id(), Some(json!("")))
        .unwrap()
        .unwrap();
    let value = Value::String("x".repeat(READ_BYTES - empty.as_str().len()));
    let line = reply::success(native.id(), Some(value)).unwrap().unwrap();
    assert_eq!(line.as_str().len(), READ_BYTES);
    assert!(matches!(
        decode(line.as_str().as_bytes()),
        Ok(Message::Reply(_))
    ));
    let mut over = line.into_string();
    over.push(' ');
    assert_eq!(
        decode(over.as_bytes()).unwrap_err().kind(),
        ErrorKind::ObservationLimit
    );
    let params = json!({"text":"x".repeat(WRITE_BYTES)});
    assert_eq!(
        RequestLine::new("ext.panes", Some(params))
            .unwrap_err()
            .kind(),
        ErrorKind::ObservationLimit
    );
    let mut raw = request.into_string();
    raw.push_str(&" ".repeat(WRITE_BYTES));
    assert!(parse_request(&raw).is_err());
}
#[test]
fn current_hello_metadata_and_strict_invalid_envelopes() {
    let Message::Hello(read) = decode(&serde_json::to_vec(&hello()).unwrap()).unwrap() else {
        panic!()
    };
    assert_eq!(read.extension().id(), "test");
    assert!(read.supports("ext.features"));
    assert!(read.advertises("ext.panes"));
    assert!(!format!("{read:?}").contains("9909396f"));
    let mut project = hello();
    project["extension"] = json!({"id":"test","scope":"project","root":"/tmp/sdk"});
    let Message::Hello(read) = decode(&serde_json::to_vec(&project).unwrap()).unwrap() else {
        panic!()
    };
    assert_eq!(read.extension().root(), Some("/tmp/sdk"));
    for (key, value) in [
        ("v", json!(2)),
        ("runId", json!("9909396F-0463-4099-82AF-95AC6815EC65")),
        ("extra", json!(0)),
        ("allow", json!(["unknown"])),
        ("methods", json!([])),
        ("extension", json!({"id":"test","scope":"project"})),
    ] {
        let mut invalid = hello();
        invalid[key] = value;
        assert_eq!(
            decode(&serde_json::to_vec(&invalid).unwrap())
                .unwrap_err()
                .kind(),
            ErrorKind::Protocol,
            "{key}"
        );
    }
    for raw in [
        b"{\"type\":\"ext.panes\",\"panes\":[],\"panes\":[]}".as_slice(),
        b"{\"type\":\"ext.panes\",\"panes\":null}",
        b"\xff",
        b"{\"type\":\"ext.result\",\"id\":1,\"ok\":true}",
    ] {
        assert!(decode(raw).is_err());
    }
    for method in ["".to_owned(), "😀".repeat(65)] {
        assert_eq!(
            RequestLine::new(&method, None).unwrap_err().kind(),
            ErrorKind::InvalidInput
        );
    }
    assert!(RequestLine::new("ext.panes", Some(Value::Null)).is_err());
}
#[test]
fn framing_handles_split_utf8_crlf_blanks_and_poisoned_partial_eof() {
    let mut framer = Framer::new();
    assert!(framer.feed(b" \t\r\n\"\xf0\x9f").unwrap().is_empty());
    assert_eq!(framer.feed(b"\x98\x80\"\r").unwrap(), Vec::<String>::new());
    assert_eq!(framer.feed(b"\n{}\n").unwrap(), vec!["\"😀\"", "{}"]);
    assert!(framer.finish().is_ok());
    assert_eq!(framer.feed(b"\x0b\n").unwrap(), vec!["\u{b}"]);
    framer.feed(b"{}").unwrap();
    assert_eq!(framer.finish().unwrap_err().kind(), ErrorKind::Truncated);
    assert_eq!(framer.held_bytes(), 0);
    assert!(framer.feed(b"\n").is_err());
    let mut invalid = Framer::new();
    assert_eq!(
        invalid.feed(b"\xff\n").unwrap_err().kind(),
        ErrorKind::Protocol
    );
    assert!(invalid.feed(b"{}\n").is_err());
}
#[test]
fn framing_exact_line_budget_and_overflow_release_partial_storage() {
    let mut f = Framer::new();
    for chunk in vec![b'x'; READ_BYTES].chunks(CHUNK_BYTES) {
        assert!(f.feed(chunk).unwrap().is_empty());
    }
    let lines = f.feed(b"\r\n").unwrap();
    assert_eq!(lines[0].len(), READ_BYTES);
    assert_eq!(f.held_bytes(), 0);
    for chunk in vec![b'x'; READ_BYTES].chunks(CHUNK_BYTES) {
        f.feed(chunk).unwrap();
    }
    assert_eq!(
        f.feed(b"x").unwrap_err().kind(),
        ErrorKind::ObservationLimit
    );
    assert_eq!(f.held_bytes(), 0);
    let mut f = Framer::new();
    assert_eq!(
        f.feed(&vec![0; CHUNK_BYTES + 1]).unwrap_err().kind(),
        ErrorKind::ObservationLimit
    );
}

#[test]
fn structural_limits_apply_inside_events_and_outbound_params() {
    let mut nested = Value::Null;
    for _ in 0..48 {
        nested = json!([nested]);
    }
    let deep = json!({"type":"custom.event","data":nested});
    assert_eq!(
        decode(&serde_json::to_vec(&deep).unwrap())
            .unwrap_err()
            .kind(),
        ErrorKind::ObservationLimit
    );
    assert_eq!(
        RequestLine::new("custom.call", Some(json!({"data":deep})))
            .unwrap_err()
            .kind(),
        ErrorKind::ObservationLimit
    );
    let wide = json!({"type":"ext.panes","panes":vec![Value::Null;65536]});
    assert_eq!(
        decode(&serde_json::to_vec(&wide).unwrap())
            .unwrap_err()
            .kind(),
        ErrorKind::ObservationLimit
    );
}
