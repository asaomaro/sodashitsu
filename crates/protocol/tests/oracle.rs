use serde_json::{Value, json};
use sodashitsu_protocol::{
    Frame, decode_frame, encode_input_frame, encode_output_frame, encode_snapshot_frame,
};

fn fixture() -> Value {
    serde_json::from_str(include_str!("../../../fixtures/binary-frames.json")).unwrap()
}
fn bytes(hex: &str) -> Vec<u8> {
    hex.as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u8::from_str_radix(std::str::from_utf8(c).unwrap(), 16).unwrap())
        .collect()
}
fn body(v: &Value) -> Vec<u8> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|n| u8::try_from(n.as_u64().unwrap()).unwrap())
        .collect()
}
fn decoded(frame: Frame<'_>) -> Value {
    match frame {
        Frame::Output { pane_id, chunk } => json!({"type":1,"paneId":pane_id,"chunk":chunk}),
        Frame::Input { pane_id, bytes } => json!({"type":3,"paneId":pane_id,"bytes":bytes}),
        Frame::Snapshot {
            pane_id,
            cols,
            rows,
            text,
        } => json!({"type":2,"paneId":pane_id,"cols":cols,"rows":rows,"text":text}),
    }
}
#[test]
fn decode_matches_existing_typescript_oracle() {
    let f = fixture();
    assert_eq!(
        f["sourceFileSha256"],
        "f66ae0903cd7dcbe2fb8481f6a0468b118c9e965a9a4b56d4306af6961d5662f"
    );
    let cases = f["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 288);
    for c in cases {
        let input = bytes(c["hex"].as_str().unwrap());
        match decode_frame(&input) {
            Ok(frame) => {
                assert!(c.get("error").is_none(), "{}", c["name"]);
                assert_eq!(decoded(frame), c["expected"], "{}", c["name"]);
            }
            Err(e) => assert_eq!(
                json!({"name":"RangeError","message":e.to_string()}),
                c["error"],
                "{}",
                c["name"]
            ),
        }
    }
}
#[test]
fn encode_matches_existing_typescript_oracle() {
    let f = fixture();
    let cases = f["encodes"].as_array().unwrap();
    assert_eq!(cases.len(), 12);
    for c in cases {
        let id = c["paneId"].as_str().unwrap();
        let b = &c["body"];
        let result = match c["kind"].as_str().unwrap() {
            "output" => encode_output_frame(id, &body(b)),
            "input" => encode_input_frame(id, &body(b)),
            "snapshot" => encode_snapshot_frame(
                id,
                u16::try_from(b["cols"].as_u64().unwrap()).unwrap(),
                u16::try_from(b["rows"].as_u64().unwrap()).unwrap(),
                b["text"].as_str().unwrap(),
            ),
            _ => panic!("unknown fixture"),
        };
        match result {
            Ok(actual) => {
                assert!(c.get("error").is_none(), "{}", c["name"]);
                assert_eq!(actual, bytes(c["hex"].as_str().unwrap()), "{}", c["name"]);
            }
            Err(e) => assert_eq!(
                json!({"name":"RangeError","message":e.to_string()}),
                c["error"],
                "{}",
                c["name"]
            ),
        }
    }
}
